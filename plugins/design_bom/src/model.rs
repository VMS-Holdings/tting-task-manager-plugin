//! What every part shares: days, versions, exact quantities, numbers given out, and the short form of an item.
use crate::app::{Cx, no};
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{ParamsFromIter, Row, params_from_iter, types::Value as Sql};
use plugin_kit::serde_json::{Value, from_str, json};
use std::cell::RefCell;
use std::collections::HashMap;

// ---------- days ----------
pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// `YYYY-MM-DD` of a day that exists.
pub fn day(text: &str) -> Option<NaiveDate> {
    (text.len() == 10).then(|| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()).flatten()
}

pub fn plus(text: &str, days: i64) -> String {
    day(text).map_or_else(|| text.to_string(), |d| (d + Duration::days(days)).to_string())
}

pub fn days_between(from: &str, to: &str) -> i64 {
    day(from).zip(day(to)).map_or(0, |(a, b)| (b - a).num_days())
}

pub fn day_of(at: i64) -> String {
    DateTime::from_timestamp_millis(at).map(|t| t.with_timezone(&Local).format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// Noon of a day here, for something written down with only its day.
pub fn noon(text: &str) -> i64 {
    let at = day(text).and_then(|d| d.and_hms_opt(12, 0, 0)).and_then(|t| Local.from_local_datetime(&t).earliest());
    at.map_or(0, |t| t.timestamp_millis())
}

/// A day argument: `None` when it is empty.
pub fn day_arg(a: &Value, k: &str) -> Out<Option<String>> {
    let text = s(a, k);
    if text.is_empty() { Ok(None) } else { day(&text).map(|_| Some(text)).ok_or(user("error.date")) }
}

/// The day something happened: today when it is not given, never one to come.
pub fn past_day(cx: &Cx, a: &Value) -> Out<String> {
    let day = day_arg(a, "day")?.unwrap_or_else(|| cx.today.clone());
    if day > cx.today { Err(user("error.date")) } else { Ok(day) }
}

// ---------- kinds and versions ----------
pub const CATEGORIES: [(&str, &str); 9] = [
    ("product", "900"),
    ("assembly", "800"),
    ("made", "100"),
    ("bought", "200"),
    ("electric", "300"),
    ("fastener", "400"),
    ("raw", "500"),
    ("other", "600"),
    ("doc", "700"),
];
pub const UNITS: [&str; 6] = ["ea", "m", "kg", "l", "m2", "set"];
const STATUSES: [&str; 4] = ["design", "proto", "prod", "old"];
const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";

pub fn kind_of(category: &str) -> &str {
    match category {
        "product" | "assembly" | "doc" => category,
        _ => "part",
    }
}

pub fn has_bom(category: &str) -> bool {
    matches!(category, "product" | "assembly")
}

pub fn rank(status: &str) -> usize {
    STATUSES.iter().position(|x| *x == status).unwrap_or(0)
}

fn is_number(rev: &str) -> bool {
    (1..=3).contains(&rev.len()) && !rev.starts_with('0') && rev.bytes().all(|b| b.is_ascii_digit())
}

fn is_letter(rev: &str) -> bool {
    (1..=2).contains(&rev.len()) && rev.bytes().all(|b| LETTERS.contains(&b))
}

/// Whether an item in `status` can have this version.
pub fn rev_fits(status: &str, rev: &str) -> bool {
    match status {
        "design" => rev.is_empty() || is_number(rev) || is_letter(rev),
        "proto" => is_number(rev),
        _ => is_letter(rev),
    }
}

/// A version as it was typed: capitals, and nothing for `-`.
pub fn rev_typed(text: &str) -> String {
    let rev = text.trim().to_uppercase();
    if rev == "-" { String::new() } else { rev }
}

/// The version after this one. `None`: there is no higher one.
pub fn rev_after(rev: &str) -> Option<String> {
    if is_number(rev) {
        return rev.parse::<u32>().ok().filter(|n| *n < 999).map(|n| (n + 1).to_string());
    }
    let at = |b: u8| LETTERS.iter().position(|x| *x == b);
    let digits: Vec<usize> = rev.bytes().map(at).collect::<Option<_>>()?;
    let n = digits.iter().fold(0, |n, d| n * LETTERS.len() + d + 1);
    let name = |n: usize| LETTERS[n % LETTERS.len()] as char;
    match n {
        n if n < LETTERS.len() => Some(name(n).to_string()),
        n if n < LETTERS.len() * (LETTERS.len() + 1) => Some([name(n / LETTERS.len() - 1), name(n)].iter().collect()),
        _ => None,
    }
}

/// The version a change gives: the next one while the status stays, the first one of a higher status.
pub fn rev_next(released: bool, status: &str, rev: &str, next: &str) -> Option<String> {
    match next {
        "design" => Some(String::new()),
        "old" => Some(if is_letter(rev) { rev.to_string() } else { "A".into() }),
        _ if released && next == status => rev_after(rev),
        "proto" => Some("1".into()),
        _ => Some("A".into()),
    }
}

// ---------- quantities ----------
const MOST_QTY: i64 = 9_999_999_999;

/// Digits in groups of three behind the first one, as thousands are written.
fn grouped(text: &str, mark: char) -> bool {
    let mut groups = text.split(mark);
    let first = groups.next().unwrap_or_default();
    !text.contains(mark) || (1..=3).contains(&first.len()) && groups.all(|g| g.len() == 3)
}

/// A number as people write it, as `1.5`. `None` when it is none. The same rule as `decimal` in ui/parts.js: a single point is
/// always for decimals, and a single comma before three digits is for thousands, except where the language writes decimals with it.
pub fn number_text(text: &str, lang: &str) -> Option<String> {
    let plain = |c: char| match c {
        '\u{ff10}'..='\u{ff19}' | '\u{ff0c}' | '\u{ff0e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    };
    let t: String = text.chars().filter(|c| !c.is_whitespace() && !"'\u{2019}".contains(*c)).map(plain).collect();
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let Some(last) = t.rfind(['.', ',']) else { return digits(&t).then_some(t) };
    let (whole, after) = (&t[..last], &t[last + 1..]);
    let mark = if t[last..].starts_with('.') { '.' } else { ',' };
    let other = if mark == '.' { ',' } else { '.' };
    if whole.is_empty() || !digits(after) {
        return (whole.is_empty() && digits(after)).then(|| format!("0.{after}"));
    }
    if whole.contains(other) {
        return (!whole.contains(mark) && grouped(whole, other)).then(|| format!("{}.{after}", whole.replace(other, "")));
    }
    if whole.contains(mark) {
        return grouped(&t, mark).then(|| t.replace(mark, ""));
    }
    let thousands = mark == ',' && after.len() == 3 && whole.len() <= 3 && !whole.starts_with('0') && !["es", "fr", "pt-BR"].contains(&lang);
    Some(if thousands { format!("{whole}{after}") } else { format!("{whole}.{after}") })
}

/// A number argument as text. What cannot be read stays as it was written, so that it is refused and not taken for another number.
pub fn number_arg(v: &Value, lang: &str) -> String {
    match v {
        Value::String(t) => number_text(t, lang).unwrap_or_else(|| t.trim().to_string()),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// 1/10000 of `0` to `999999.9999`.
pub fn qty(text: &str) -> Option<i64> {
    let q = Exact::parse(text)?;
    (q.scale <= 4).then(|| q.n.checked_mul(10i128.pow(4 - q.scale))).flatten().and_then(|n| i64::try_from(n).ok()).filter(|n| *n <= MOST_QTY)
}

pub fn qty_text(n: i64) -> String {
    Exact::of(n).text()
}

/// A decimal that keeps every digit a product of quantities has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exact {
    n: i128,
    scale: u32,
}

/// Below this many decimals a product is only cut when it would not fit otherwise.
const KEEP: u32 = 12;

impl Exact {
    pub const ONE: Exact = Exact { n: 1, scale: 0 };
    pub const ZERO: Exact = Exact { n: 0, scale: 0 };

    pub fn of(tenthousandths: i64) -> Self {
        Exact { n: tenthousandths.into(), scale: 4 }.trim()
    }

    pub fn whole(n: i64) -> Self {
        Exact { n: n.into(), scale: 0 }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        let digits = format!("{whole}{part}");
        let fine = !whole.is_empty() && (part.is_empty() != text.contains('.')) && digits.bytes().all(|b| b.is_ascii_digit());
        (fine && digits.len() <= 38).then(|| digits.parse().ok()).flatten().map(|n| Exact { n, scale: part.len() as u32 }.trim())
    }

    fn trim(mut self) -> Self {
        while self.scale > 0 && self.n % 10 == 0 {
            self.n /= 10;
            self.scale -= 1;
        }
        self
    }

    fn cut(self, scale: u32) -> Self {
        if self.scale <= scale {
            return self;
        }
        let by = 10i128.pow(self.scale - scale);
        Exact { n: (self.n + by / 2) / by, scale }
    }

    pub fn times(self, by: Self) -> Option<Self> {
        let (mut a, mut b) = (self, by);
        loop {
            if let Some(n) = a.n.checked_mul(b.n) {
                return Some(Exact { n, scale: a.scale + b.scale }.trim().cut(30));
            }
            let longer = if a.scale >= b.scale { &mut a } else { &mut b };
            if longer.scale <= KEEP {
                return None;
            }
            *longer = longer.cut(longer.scale - 1);
        }
    }

    pub fn plus(self, more: Self) -> Option<Self> {
        let (a, b) = if self.scale >= more.scale { (self, more) } else { (more, self) };
        let grown = 10i128.checked_pow(a.scale - b.scale).and_then(|by| b.n.checked_mul(by));
        match grown.and_then(|n| a.n.checked_add(n)) {
            Some(n) => Some(Exact { n, scale: a.scale }.trim()),
            None if a.scale > KEEP => a.cut(a.scale - 1).plus(b),
            None => None,
        }
    }

    pub fn text(self) -> String {
        if self.scale == 0 {
            return self.n.to_string();
        }
        let digits = format!("{:0>width$}", self.n, width = self.scale as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - self.scale as usize);
        format!("{whole}.{part}")
    }

    /// For people: rounded to four decimals.
    pub fn shown(self) -> String {
        self.cut(4).trim().text()
    }
}

// ---------- arguments ----------
pub fn id(a: &Value, k: &str) -> Out<i64> {
    a[k].as_i64().ok_or(user("error.gone"))
}

pub fn on(a: &Value, k: &str) -> bool {
    a[k].as_bool().unwrap_or(false)
}

pub fn rows<'a>(a: &'a Value, k: &str) -> &'a [Value] {
    a[k].as_array().map_or(&[], Vec::as_slice)
}

pub fn labels(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in v.as_array().into_iter().flatten().filter_map(Value::as_str).flat_map(|t| t.split(',')) {
        if !t.trim().is_empty() && !out.iter().any(|x| x == t.trim()) {
            out.push(t.trim().to_string());
        }
    }
    out
}

pub fn parsed(text: &str) -> Value {
    from_str(text).unwrap_or(Value::Null)
}

/// `LIKE` for a text found anywhere.
pub fn like(q: &str) -> String {
    format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

/// Conditions of a list with the values they compare to.
#[derive(Default)]
pub struct Filter {
    parts: Vec<String>,
    with: Vec<Sql>,
}

impl Filter {
    pub fn only(&mut self, condition: &str) {
        self.parts.push(format!("({condition})"));
    }

    /// `?` in the condition stands for the value.
    pub fn add(&mut self, condition: &str, value: impl Into<Sql>) {
        self.with.push(value.into());
        self.only(&condition.replace('?', &format!("?{}", self.with.len())));
    }

    /// Nothing is left out when the value is empty.
    pub fn is(&mut self, column: &str, value: String) {
        if !value.is_empty() {
            self.add(&format!("{column} = ?"), value);
        }
    }

    /// The text anywhere in one of the columns.
    pub fn find(&mut self, q: &str, columns: &[&str]) {
        if !q.is_empty() {
            let any: Vec<String> = columns.iter().map(|c| format!("{c} LIKE ? ESCAPE '\\'")).collect();
            self.add(&any.join(" OR "), like(q));
        }
    }

    pub fn sql(&self) -> String {
        if self.parts.is_empty() { "1".into() } else { self.parts.join(" AND ") }
    }

    pub fn with(&self) -> ParamsFromIter<&Vec<Sql>> {
        params_from_iter(&self.with)
    }
}

pub fn page(a: &Value) -> (i64, i64) {
    (a["limit"].as_i64().unwrap_or(300).clamp(1, 5000), a["offset"].as_i64().unwrap_or(0).max(0))
}

pub fn words(list: &[String]) -> String {
    list.join(", ")
}

// ---------- numbers ----------
fn count_up(cx: &Cx, key: &str) -> Out<i64> {
    cx.c.execute("INSERT INTO counters (key, n) VALUES (?1, 1) ON CONFLICT (key) DO UPDATE SET n = n + 1", [key])?;
    Ok(db::count(cx.c, "SELECT n FROM counters WHERE key = ?1", [key])?)
}

pub fn item_number(cx: &Cx, category: &str) -> Out<String> {
    let prefix = CATEGORIES.iter().find(|c| c.0 == category).ok_or(user("error.category"))?.1;
    Ok(format!("{prefix}-{:05}", count_up(cx, prefix)?))
}

pub fn change_number(cx: &Cx, kind: &str) -> Out<String> {
    Ok(format!("{}-{:05}", kind.to_uppercase(), count_up(cx, kind)?))
}

pub fn lot_number(cx: &Cx) -> Out<i64> {
    count_up(cx, "lot")
}

pub fn next_lot(cx: &Cx) -> Out<i64> {
    Ok(db::count(cx.c, "SELECT coalesce(max(n), 0) + 1 FROM counters WHERE key = 'lot'", [])?)
}

pub fn lot_name(n: i64) -> String {
    format!("LOT-{n:05}")
}

// ---------- items ----------
#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub number: String,
    pub category: String,
    pub name: String,
    pub ext: String,
    pub descr: String,
    pub unit: String,
    pub weight: Option<i64>,
    pub labels: Value,
    pub status: String,
    pub rev: String,
    pub photo: Option<String>,
    pub draws: Option<i64>,
    pub draws_rev: Option<String>,
    pub file: Option<i64>,
    pub rel: Option<i64>,
    pub changed: bool,
    pub src: Option<(String, String)>,
    pub sample: bool,
    pub created: i64,
    pub updated: i64,
    pub v: i64,
}

fn item_row(r: &Row) -> plugin_kit::rusqlite::Result<Item> {
    Ok(Item {
        id: r.get("id")?,
        number: r.get("number")?,
        category: r.get("category")?,
        name: r.get("name")?,
        ext: r.get("ext")?,
        descr: r.get("descr")?,
        unit: r.get("unit")?,
        weight: r.get("weight")?,
        labels: parsed(&r.get::<_, String>("labels")?),
        status: r.get("status")?,
        rev: r.get("rev")?,
        photo: r.get("photo")?,
        draws: r.get("draws")?,
        draws_rev: r.get("draws_rev")?,
        file: r.get("file")?,
        rel: r.get("rel")?,
        changed: r.get("changed")?,
        src: r.get::<_, Option<String>>("src_plugin")?.zip(r.get("src_id")?),
        sample: r.get("sample")?,
        created: r.get("created")?,
        updated: r.get("updated")?,
        v: r.get("v")?,
    })
}

pub fn item(cx: &Cx, id: i64) -> Out<Item> {
    db::one(cx.c, "SELECT * FROM items WHERE id = ?1", [id], item_row)?.ok_or(user("error.gone"))
}

impl Item {
    pub fn title(&self) -> String {
        format!("{} {}", self.number, self.name)
    }

    pub fn kind(&self) -> &str {
        kind_of(&self.category)
    }
}

/// The change that holds an item: one waiting for approval first, else the newest draft.
const HELD: &str = "(SELECT c.id FROM change_lines l JOIN changes c ON c.id = l.change WHERE l.item = i.id
  AND (c.state = 'draft' AND l.auto = 0 OR c.state = 'open' AND c.result = 'none') ORDER BY c.state DESC, c.id DESC LIMIT 1)";

pub fn brief(cx: &Cx, id: i64) -> Rpc {
    let sql = format!(
        "SELECT i.*, r.rev AS last_rev, r.status AS last_status, c.id AS held, c.number AS held_number, c.state AS held_state, h.next_rev, h.next_status
         FROM items i LEFT JOIN releases r ON r.id = i.rel LEFT JOIN changes c ON c.id = {HELD}
         LEFT JOIN change_lines h ON h.change = c.id AND h.item = i.id WHERE i.id = ?1"
    );
    let found = db::one(cx.c, &sql, [id], |r| {
        let i = item_row(r)?;
        let lock = match r.get::<_, Option<i64>>("held")? {
            Some(change) => json!({ "change": change, "number": r.get::<_, String>("held_number")?, "state": r.get::<_, String>("held_state")?,
                "next_rev": r.get::<_, String>("next_rev")?, "next_status": r.get::<_, String>("next_status")? }),
            None => Value::Null,
        };
        let last = match i.rel {
            Some(rel) => json!({ "rel": rel, "rev": r.get::<_, String>("last_rev")?, "status": r.get::<_, String>("last_status")? }),
            None => Value::Null,
        };
        Ok(json!({ "id": i.id, "number": i.number, "name": i.name, "ext": i.ext, "kind": i.kind(), "category": i.category, "unit": i.unit,
            "status": i.status, "rev": i.rev, "changed": i.changed, "sample": i.sample, "photo": i.photo, "lock": lock, "last": last }))
    })?;
    found.ok_or(user("error.gone"))
}

/// Each item is read once, however many rows name it.
pub struct Briefs<'a> {
    cx: &'a Cx<'a>,
    seen: RefCell<HashMap<i64, Value>>,
}

impl<'a> Briefs<'a> {
    pub fn new(cx: &'a Cx<'a>) -> Self {
        Briefs { cx, seen: RefCell::default() }
    }

    pub fn get(&self, id: i64) -> Rpc {
        if let Some(b) = self.seen.borrow().get(&id) {
            return Ok(b.clone());
        }
        let b = brief(self.cx, id)?;
        self.seen.borrow_mut().insert(id, b.clone());
        Ok(b)
    }

    pub fn all(&self, ids: &[i64]) -> Out<Vec<Value>> {
        ids.iter().map(|id| self.get(*id)).collect()
    }

    /// An item of an old version, as it was named then when it has been deleted since.
    pub fn kept(&self, id: i64, then: &Value) -> Value {
        self.get(id).unwrap_or_else(|_| {
            let category = then["category"].as_str().unwrap_or("other");
            json!({ "id": id, "number": then["number"], "name": then["name"], "ext": "", "kind": kind_of(category), "category": category,
                "unit": then["unit"], "status": then["status"], "rev": then["rev"], "changed": false, "sample": false, "photo": null, "lock": null,
                "last": null, "gone": true })
        })
    }
}

/// The change waiting for approval that locks an item.
pub fn open_change(cx: &Cx, item: i64) -> Out<Option<(i64, String)>> {
    let sql = "SELECT c.id, c.number FROM change_lines l JOIN changes c ON c.id = l.change WHERE l.item = ?1 AND c.state = 'open' AND c.result = 'none'";
    Ok(db::one(cx.c, sql, [item], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// An item whose content may be changed now.
pub fn free(cx: &Cx, id: i64) -> Out<Item> {
    let i = item(cx, id)?;
    if let Some((_, number)) = open_change(cx, id)? {
        return Err(no("locked", json!({ "number": number })));
    }
    if i.status == "old" { Err(user("error.is_old")) } else { Ok(i) }
}

/// Items by their number, else by their outside number, else by their exact name.
pub fn find(cx: &Cx, word: &str) -> Out<Vec<i64>> {
    let word = word.trim();
    if word.is_empty() {
        return Ok(vec![]);
    }
    for by in ["number = upper(?1)", "trim(ext) <> '' AND lower(trim(ext)) = lower(?1)", "name = ?1"] {
        let hits = ids(cx, &format!("SELECT id FROM items WHERE {by} ORDER BY number"), &[word.to_string().into()])?;
        if !hits.is_empty() {
            return Ok(hits);
        }
    }
    Ok(vec![])
}

pub fn ids(cx: &Cx, sql: &str, with: &[Sql]) -> Out<Vec<i64>> {
    Ok(db::all(cx.c, sql, params_from_iter(with), |r| r.get(0))?)
}

pub fn names(cx: &Cx, items: &[i64]) -> Out<String> {
    let all = items.iter().take(5).map(|i| item(cx, *i).map(|x| x.title())).collect::<Out<Vec<_>>>()?;
    Ok(words(&all) + if items.len() > 5 { " …" } else { "" })
}
