//! Reports with their fields and lines in SQLite. The screen, the tools and the files all go through here.
use crate::catalog::{self, FIELDS};
use crate::day;
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, OptionalExtension, Row, params};
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{db, now_ms, unique};
use std::collections::BTreeMap;

pub const STAFF_MOST: usize = 2000;
const LINES_MOST: i64 = 500;
const KEEP_REMOVED_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Report {
    pub id: i64,
    pub year: i32,
    pub sample: bool,
    pub submitted: Option<String>,
    pub fix_asked: Option<String>,
    pub fix_due: Option<String>,
    pub fixed: Option<String>,
    pub approved: bool,
    pub done: bool,
    /// Something in the sample was changed by hand.
    pub touched: bool,
    pub at: i64,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub value: Value,
    /// `hand`, `material`, `last` (from the report of the year before), `plugin` or `ai`.
    pub origin: String,
    pub material: Option<i64>,
    pub quote: String,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub id: i64,
    pub kind: String,
    pub data: Value,
    pub rev: i64,
    pub origin: String,
    pub material: Option<i64>,
    pub quote: String,
    pub outer: Option<String>,
}

/// Where a value comes from.
#[derive(Debug, Clone, Default)]
pub struct From {
    pub origin: &'static str,
    pub material: Option<i64>,
    pub quote: String,
    pub outer: Option<String>,
    pub note: String,
}
impl From {
    pub fn hand() -> Self {
        From { origin: "hand", ..From::default() }
    }
}

/// Everything of one report, read at once.
pub struct Book {
    pub report: Report,
    pub fields: BTreeMap<String, Field>,
    pub lines: Vec<Line>,
    /// The day the rules look from. For the sample it is a day at which it always looks the same.
    pub today: NaiveDate,
}

impl Line {
    fn of(r: &Row<'_>) -> plugin_kit::rusqlite::Result<Self> {
        let data: String = r.get(2)?;
        Ok(Line { id: r.get(0)?, kind: r.get(1)?, data: serde_json::from_str(&data).unwrap_or(Value::Null), rev: r.get(3)?, origin: r.get(4)?, material: r.get(5)?, quote: r.get(6)?, outer: r.get(7)? })
    }
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "rev": self.rev, "origin": self.origin, "material": self.material, "quote": self.quote, "data": self.data })
    }
    pub fn s(&self, k: &str) -> &str {
        self.data[k].as_str().unwrap_or_default()
    }
    pub fn n(&self, k: &str) -> Option<i64> {
        self.data[k].as_i64()
    }
    pub fn date(&self, k: &str) -> Option<NaiveDate> {
        self.data[k].as_str().and_then(day::parse)
    }
}
const LINE: &str = "id, kind, data, rev, origin, material, quote, outer_id";

impl Report {
    fn of(r: &Row<'_>) -> plugin_kit::rusqlite::Result<Self> {
        Ok(Report { id: r.get(0)?, year: r.get(1)?, sample: r.get(2)?, submitted: r.get(3)?, fix_asked: r.get(4)?, fix_due: r.get(5)?, fixed: r.get(6)?, approved: r.get(7)?, done: r.get(8)?, touched: r.get(9)?, at: r.get(10)? })
    }
    /// The day "until today" is measured from.
    pub fn today(&self) -> NaiveDate {
        if self.sample { day::ymd(self.year + 1, 3, 2) } else { day::today() }
    }
}
const REPORT: &str = "id, year, sample, submitted, fix_asked, fix_due, fixed, approved, done, touched, at";

// ---------- reports ----------
pub fn reports(c: &Connection) -> Out<Vec<Report>> {
    Ok(db::all(c, &format!("SELECT {REPORT} FROM reports ORDER BY year DESC, sample"), [], Report::of)?)
}
pub fn report(c: &Connection, id: i64) -> Out<Report> {
    db::one(c, &format!("SELECT {REPORT} FROM reports WHERE id = ?1"), [id], Report::of)?.ok_or_else(|| user("error.no_report"))
}
pub fn of_year(c: &Connection, year: i32) -> Out<Option<Report>> {
    Ok(db::one(c, &format!("SELECT {REPORT} FROM reports WHERE year = ?1 AND sample = 0"), [year], Report::of)?)
}
/// The newest report before `year`, without the sample.
pub fn before(c: &Connection, year: i32) -> Out<Option<Report>> {
    Ok(db::one(c, &format!("SELECT {REPORT} FROM reports WHERE year < ?1 AND sample = 0 ORDER BY year DESC LIMIT 1"), [year], Report::of)?)
}
pub fn insert_report(c: &Connection, year: i32, sample: bool) -> Out<i64> {
    c.execute("INSERT INTO reports (year, sample, at) VALUES (?1, ?2, ?3)", params![year, sample, now_ms()])?;
    Ok(c.last_insert_rowid())
}
/// Marks that something was saved. The first change of the sample by hand is remembered: it is asked about before it goes.
pub fn touch(c: &Connection, report: i64) -> Out<()> {
    c.execute("UPDATE reports SET at = ?2, touched = 1 WHERE id = ?1", params![report, now_ms()])?;
    db::bump(c)?;
    Ok(())
}

/// `set` holds some of `submitted`, `fix_asked`, `fix_due`, `fixed` (dates or null), `approved` and `done`.
pub fn set_report(c: &Connection, id: i64, set: &Value) -> Out<()> {
    let mut r = report(c, id)?;
    let date = |k: &str, was: &Option<String>| -> Out<Option<String>> {
        if set.get(k).is_none() { return Ok(was.clone()) }
        Ok(catalog::clean(catalog::K::Date, &set[k])?.as_str().map(String::from))
    };
    (r.submitted, r.fix_asked, r.fix_due, r.fixed) = (date("submitted", &r.submitted)?, date("fix_asked", &r.fix_asked)?, date("fix_due", &r.fix_due)?, date("fixed", &r.fixed)?);
    // Each day needs the one before it. YYYY-MM-DD sorts as text.
    for (first, then) in [(&r.submitted, &r.fix_asked), (&r.fix_asked, &r.fix_due), (&r.fix_asked, &r.fixed)] {
        match (first, then) {
            (None, Some(_)) => return Err(user("bad.day_missing")),
            (Some(a), Some(b)) if b < a => return Err(user("bad.day_order")),
            _ => {}
        }
    }
    r.approved = set["approved"].as_bool().unwrap_or(r.approved);
    r.done = set["done"].as_bool().unwrap_or(r.done);
    if r.approved && r.submitted.is_none() {
        return Err(user("bad.day_missing"));
    }
    c.execute(
        "UPDATE reports SET submitted = ?2, fix_asked = ?3, fix_due = ?4, fixed = ?5, approved = ?6, done = ?7 WHERE id = ?1",
        params![id, r.submitted, r.fix_asked, r.fix_due, r.fixed, r.approved, r.done],
    )?;
    touch(c, id)
}
/// Gives back the paths of the attached files, for the caller to remove.
pub fn delete_report(c: &Connection, id: i64) -> Out<Vec<String>> {
    report(c, id)?;
    let paths = db::all(c, "SELECT path FROM files WHERE report = ?1", [id], |r| r.get(0))?;
    for table in ["fields", "lines", "materials", "files", "passed", "remarks"] {
        c.execute(&format!("DELETE FROM {table} WHERE report = ?1"), [id])?;
    }
    c.execute("DELETE FROM reports WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(paths)
}

// ---------- reading ----------
pub fn book(c: &Connection, id: i64) -> Out<Book> {
    let report = report(c, id)?;
    let fields = db::all(c, "SELECT key, value, origin, material, quote, note FROM fields WHERE report = ?1", [id], |r| {
        let value: String = r.get(1)?;
        Ok((r.get(0)?, Field { value: serde_json::from_str(&value).unwrap_or(Value::Null), origin: r.get(2)?, material: r.get(3)?, quote: r.get(4)?, note: r.get(5)? }))
    })?;
    let lines = db::all(c, &format!("SELECT {LINE} FROM lines WHERE report = ?1 ORDER BY kind, id"), [id], Line::of)?;
    let today = report.today();
    Ok(Book { report, fields: fields.into_iter().collect(), lines, today })
}
pub fn line(c: &Connection, id: i64) -> Out<Option<(i64, Line)>> {
    let of = |r: &Row<'_>| Ok((r.get(8)?, Line::of(r)?));
    Ok(db::one(c, &format!("SELECT {LINE}, report FROM lines WHERE id = ?1"), [id], of)?)
}

impl Book {
    pub fn year(&self) -> i32 {
        self.report.year
    }
    pub fn get(&self, key: &str) -> &Value {
        self.fields.get(key).map_or(&Value::Null, |f| &f.value)
    }
    pub fn s(&self, key: &str) -> &str {
        self.get(key).as_str().unwrap_or_default()
    }
    pub fn n(&self, key: &str) -> Option<i64> {
        self.get(key).as_i64()
    }
    pub fn yes(&self, key: &str) -> bool {
        *self.get(key) == true || *self.get(key) == "yes"
    }
    pub fn of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Line> + 'a {
        self.lines.iter().filter(move |l| l.kind == kind)
    }
}

// ---------- fields ----------
fn field_now(c: &Connection, report: i64, key: &str) -> Out<Value> {
    let v: Option<String> = c.query_row("SELECT value FROM fields WHERE report = ?1 AND key = ?2", params![report, key], |r| r.get(0)).optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null))
}
/// Saves without looking at what was there. `value` was checked.
pub fn write_field(c: &Connection, report: i64, key: &str, value: &Value, from: &From) -> Out<()> {
    if value.is_null() {
        c.execute("DELETE FROM fields WHERE report = ?1 AND key = ?2", params![report, key])?;
        return Ok(());
    }
    c.execute(
        "INSERT INTO fields (report, key, value, origin, material, quote, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (report, key) DO UPDATE SET value = excluded.value, origin = excluded.origin, material = excluded.material, quote = excluded.quote, note = excluded.note",
        params![report, key, value.to_string(), from.origin, from.material, from.quote, from.note],
    )?;
    Ok(())
}
/// `was` is the value the person began from. When somebody changed it since, nothing is saved: `{ clash: <the value now> }`.
/// Without `was` it is not compared.
pub fn set_field(c: &Connection, id: i64, key: &str, was: Option<&Value>, value: &Value, from: &From) -> Out<Value> {
    let done = put_field(c, id, key, was, value, from)?;
    if done.get("clash").is_none() { support_fits(c, id, &[key])? }
    Ok(done)
}
/// The support mixed into the sales is never more than the sales. `keys` were just written: the error is about one of them.
pub fn support_fits(c: &Connection, id: i64, keys: &[&str]) -> Out<()> {
    let of = |key: &str| Ok::<_, plugin_kit::rpc::Fault>(field_now(c, id, key)?.as_i64());
    let one = |key: &str| keys.contains(&key);
    if !one("finance.sales") && !one("finance.mixed_support") || !of("finance.mixed_support")?.zip(of("finance.sales")?).is_some_and(|(part, all)| part > all) {
        return Ok(());
    }
    Err(user(if one("finance.mixed_support") { "bad.more_than_sales" } else { "bad.less_than_support" }))
}
/// `set_field` for one of several that are looked at together afterwards.
pub fn put_field(c: &Connection, id: i64, key: &str, was: Option<&Value>, value: &Value, from: &From) -> Out<Value> {
    report(c, id)?;
    let value = catalog::clean_field(key, value)?;
    let now = field_now(c, id, key)?;
    if now == value && from.origin == "hand" {
        c.execute("UPDATE fields SET origin = 'hand' WHERE report = ?1 AND key = ?2 AND origin = 'last'", params![id, key])?;
        db::bump(c)?;
        return Ok(json!({ "value": value }));
    }
    if let Some(was) = was && now != value && catalog::clean_field(key, was).unwrap_or(Value::Null) != now {
        return Ok(json!({ "clash": now }));
    }
    write_field(c, id, key, &value, from)?;
    c.execute("DELETE FROM remarks WHERE report = ?1 AND key = ?2 AND (?3 OR instr(?4, quote) = 0)", params![id, key, value.is_null(), value.as_str().unwrap_or_default()])?;
    touch(c, id)?;
    Ok(json!({ "value": value }))
}

/// What came from the last report was looked at and is still right.
pub fn keep(c: &Connection, id: i64, section: Option<&str>, keys: &[String], lines: &[i64]) -> Out<usize> {
    let book = book(c, id)?;
    let mut n = 0;
    for f in FIELDS.iter().filter(|f| section == Some(catalog::section(f.key)) || keys.iter().any(|k| k == f.key)) {
        n += c.execute("UPDATE fields SET origin = 'hand' WHERE report = ?1 AND key = ?2 AND origin = 'last'", params![id, f.key])?;
    }
    for l in book.lines.iter().filter(|l| l.origin == "last" && (section == Some(catalog::section_of_line(&l.kind)) || lines.contains(&l.id))) {
        n += c.execute("UPDATE lines SET origin = 'hand', rev = rev + 1 WHERE id = ?1", [l.id])?;
    }
    touch(c, id)?;
    Ok(n)
}

// ---------- lines ----------
/// `data` was checked.
pub fn insert_line(c: &Connection, report: i64, kind: &str, data: &Value, from: &From) -> Out<i64> {
    c.prepare_cached("INSERT INTO lines (report, kind, data, origin, material, quote, outer_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute(params![report, kind, data.to_string(), from.origin, from.material, from.quote, from.outer])?;
    Ok(c.last_insert_rowid())
}
fn room(c: &Connection, report: i64, kind: &str, more: usize) -> Out<()> {
    let n = db::count(c, "SELECT count(*) FROM lines WHERE report = ?1 AND kind = ?2", params![report, kind])?;
    let most = if kind == "staff" { STAFF_MOST as i64 } else { LINES_MOST };
    if n + more as i64 > most { Err(user("error.full")) } else { Ok(()) }
}
/// What has to hold between a line and the others.
fn settle(c: &Connection, report: i64, kind: &str, id: Option<i64>, data: &mut Value) -> Out<()> {
    if kind == "meeting" {
        let body = data["body"].as_i64().and_then(|b| line(c, b).ok().flatten()).filter(|(r, l)| *r == report && l.kind == "body");
        if body.is_none() {
            return Err(user("bad.body"));
        }
    }
    if kind == "body" {
        let others = db::all(c, &format!("SELECT {LINE} FROM lines WHERE report = ?1 AND kind = 'body' AND id <> ?2"), params![report, id.unwrap_or(0)], Line::of)?;
        if others.iter().any(|o| o.data["kind"] == data["kind"] && o.data["name"] == data["name"]) {
            return Err(user("bad.body_twice"));
        }
        let main = others.iter().find(|o| o.data["main"] == true);
        match main {
            None => data["main"] = json!(true),
            Some(m) if data["main"] == true => {
                let mut d = m.data.clone();
                d["main"] = json!(false);
                c.execute("UPDATE lines SET data = ?2, rev = rev + 1 WHERE id = ?1", params![m.id, d.to_string()])?;
            }
            _ => {}
        }
    }
    Ok(())
}
/// Adds one line. `{ id, rev }`.
pub fn add_line(c: &Connection, id: i64, kind: &str, data: &Value, from: &From) -> Out<Value> {
    let r = report(c, id)?;
    let mut data = catalog::clean_line(kind, data, r.year, r.today())?;
    room(c, id, kind, 1)?;
    settle(c, id, kind, None, &mut data)?;
    let line = insert_line(c, id, kind, &data, from)?;
    touch(c, id)?;
    Ok(json!({ "id": line, "rev": 1, "data": data }))
}
/// Changes one line. When it is not the one the person opened: `{ clash: <the line now> }`, or `{ gone: true }`.
pub fn change_line(c: &Connection, line_id: i64, rev: Option<i64>, data: &Value) -> Out<Value> {
    let Some((id, now)) = line(c, line_id)? else { return Ok(json!({ "gone": true })) };
    if rev.is_some_and(|r| r != now.rev) {
        return Ok(json!({ "clash": now.json() }));
    }
    let r = report(c, id)?;
    let mut data = catalog::clean_line(&now.kind, data, r.year, r.today())?;
    settle(c, id, &now.kind, Some(line_id), &mut data)?;
    c.execute("UPDATE lines SET data = ?2, rev = rev + 1, origin = CASE origin WHEN 'last' THEN 'hand' ELSE origin END WHERE id = ?1", params![line_id, data.to_string()])?;
    touch(c, id)?;
    Ok(json!({ "id": line_id, "rev": now.rev + 1, "data": data }))
}
/// `a` of `line.add` or `line.set`. Its `body` is a new one that is made for the meeting, and goes again when the meeting is refused.
pub fn save_line(c: &Connection, a: &Value) -> Out<Value> {
    let (line_id, rev) = (a["line"].as_i64(), a["rev"].as_i64());
    let mut data = a["data"].clone();
    let mut id = a["id"].as_i64().unwrap_or_default();
    if a["body"].is_object() {
        if let Some(l) = line_id {
            match line(c, l)? {
                Some((report, now)) if rev.is_none_or(|r| r == now.rev) => id = report,
                _ => return change_line(c, l, rev, &data),
            }
        }
        data["body"] = add_line(c, id, "body", &a["body"], &From::hand())?["id"].clone();
    }
    match line_id {
        Some(l) => change_line(c, l, rev, &data),
        None => add_line(c, id, a["kind"].as_str().unwrap_or_default(), &data, &From::hand()),
    }
}
/// Removes lines of one report and gives a token that brings them back for ten minutes. A body takes its meetings along.
pub fn delete_lines(c: &Connection, report_id: i64, ids: &[i64]) -> Out<Value> {
    let book = book(c, report_id)?;
    let gone: Vec<&Line> = book.lines.iter().filter(|l| ids.contains(&l.id) || (l.kind == "meeting" && l.n("body").is_some_and(|b| ids.contains(&b)))).collect();
    let kept: Vec<Value> = gone
        .iter()
        .map(|l| json!({ "id": l.id, "kind": l.kind, "data": l.data, "rev": l.rev, "origin": l.origin, "material": l.material, "quote": l.quote, "outer": l.outer }))
        .collect();
    for l in &gone {
        c.prepare_cached("DELETE FROM lines WHERE id = ?1")?.execute([l.id])?;
    }
    let token = unique();
    c.execute("DELETE FROM removed WHERE at < ?1", [now_ms() - KEEP_REMOVED_MS])?;
    c.execute("INSERT INTO removed (token, data, at) VALUES (?1, ?2, ?3)", params![token, json!({ "report": report_id, "lines": kept }).to_string(), now_ms()])?;
    touch(c, report_id)?;
    Ok(json!({ "n": kept.len(), "token": token }))
}
/// The fields as they are kept, for `note_fields`. One that is empty has a value of null.
pub fn raw_fields(c: &Connection, id: i64, keys: &[&str]) -> Out<Vec<Value>> {
    let now = |key: &&str| {
        let row = c.query_row("SELECT value, origin, material, quote, note FROM fields WHERE report = ?1 AND key = ?2", params![id, key], |r| {
            Ok(json!({ "key": key, "value": r.get::<_, String>(0)?, "origin": r.get::<_, String>(1)?, "material": r.get::<_, Option<i64>>(2)?, "quote": r.get::<_, String>(3)?, "note": r.get::<_, String>(4)? }))
        });
        Ok(row.optional()?.unwrap_or_else(|| json!({ "key": key, "value": null })))
    };
    keys.iter().map(now).collect()
}
/// `before` are fields a material wrote over. They come back unless somebody has changed them since.
pub fn note_fields(c: &Connection, token: &str, material: i64, before: &[Value]) -> Out<()> {
    note(c, token, "fields", json!({ "material": material, "before": before }))
}
fn restore_fields(c: &Connection, id: i64, of: &Value) -> Out<()> {
    for f in of["before"].as_array().into_iter().flatten() {
        let (key, material) = (f["key"].as_str(), of["material"].as_i64());
        if f["value"].is_null() {
            c.execute("DELETE FROM fields WHERE report = ?1 AND key = ?2 AND material = ?3", params![id, key, material])?;
        } else {
            c.execute(
                "UPDATE fields SET value = ?4, origin = ?5, material = ?6, quote = ?7, note = ?8 WHERE report = ?1 AND key = ?2 AND material = ?3",
                params![id, key, material, f["value"].as_str(), f["origin"].as_str(), f["material"].as_i64(), f["quote"].as_str(), f["note"].as_str()],
            )?;
        }
    }
    support_fits(c, id, &["finance.sales"])
}
/// `added` are lines that came in their place and go again.
pub fn note_added(c: &Connection, token: &str, added: &[i64]) -> Out<()> {
    note(c, token, "added", json!(added))
}
fn note(c: &Connection, token: &str, what: &str, v: Value) -> Out<()> {
    let data: String = c.query_row("SELECT data FROM removed WHERE token = ?1", [token], |r| r.get(0))?;
    let mut data: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
    data[what] = v;
    c.execute("UPDATE removed SET data = ?2 WHERE token = ?1", params![token, data.to_string()])?;
    Ok(())
}
pub fn restore(c: &Connection, token: &str) -> Out<Value> {
    let data: Option<String> = c.query_row("SELECT data FROM removed WHERE token = ?1 AND at >= ?2", params![token, now_ms() - KEEP_REMOVED_MS], |r| r.get(0)).optional()?;
    let data: Value = data.and_then(|d| serde_json::from_str(&d).ok()).ok_or_else(|| user("error.too_late"))?;
    let id = data["report"].as_i64().unwrap_or_default();
    report(c, id)?;
    for a in data["added"].as_array().into_iter().flatten() {
        c.execute("DELETE FROM lines WHERE id = ?1", [a.as_i64()])?;
    }
    let mut lines = data["lines"].as_array().cloned().unwrap_or_default();
    let bodies: Vec<Line> = book(c, id)?.of("body").cloned().collect();
    let back = |body: &Value| lines.iter().any(|l| l["kind"] == "body" && l["id"] == *body);
    if lines.iter().any(|l| l["kind"] == "meeting" && !back(&l["data"]["body"]) && !bodies.iter().any(|b| l["data"]["body"] == b.id)) {
        return Err(user("bad.body"));
    }
    for l in lines.iter_mut().filter(|l| l["kind"] == "body") {
        if bodies.iter().any(|b| b.data["kind"] == l["data"]["kind"] && b.data["name"] == l["data"]["name"]) {
            return Err(user("bad.body_twice"));
        }
        // Another one was made the main one since.
        if bodies.iter().any(|b| b.data["main"] == true) {
            l["data"]["main"] = json!(false);
        }
    }
    for l in &lines {
        c.execute(
            "INSERT OR IGNORE INTO lines (id, report, kind, data, rev, origin, material, quote, outer_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![l["id"].as_i64(), id, l["kind"].as_str(), l["data"].to_string(), l["rev"].as_i64().unwrap_or(1) + 1, l["origin"].as_str(), l["material"].as_i64(), l["quote"].as_str(), l["outer"].as_str()],
        )?;
    }
    restore_fields(c, id, &data["fields"])?;
    c.execute("DELETE FROM removed WHERE token = ?1", [token])?;
    touch(c, id)?;
    Ok(json!({ "n": lines.len(), "report": id }))
}
/// Puts many checked lines in, in place of those there (`replace`) or beside them. `{ added, skipped, token }`: the token takes it back.
pub fn put_lines(c: &Connection, id: i64, kind: &str, new: &[(Value, From)], replace: bool) -> Out<Value> {
    let there: Vec<Line> = db::all(c, &format!("SELECT {LINE} FROM lines WHERE report = ?1 AND kind = ?2"), params![id, kind], Line::of)?;
    let out: Vec<i64> = if replace { there.iter().map(|l| l.id).collect() } else { vec![] };
    let gone = delete_lines(c, id, &out)?;
    let fresh: Vec<&(Value, From)> = new
        .iter()
        .filter(|(d, f)| replace || !there.iter().any(|l| catalog::same_line(kind, &l.data, d) || (f.outer.is_some() && l.outer == f.outer)))
        .collect();
    room(c, id, kind, fresh.len())?;
    let mut added = vec![];
    for (d, f) in &fresh {
        added.push(insert_line(c, id, kind, d, f)?);
    }
    let token = gone["token"].as_str().unwrap_or_default();
    note_added(c, token, &added)?;
    touch(c, id)?;
    Ok(json!({ "added": added.len(), "skipped": new.len() - fresh.len(), "token": token, "ids": added }))
}

// ---------- the report of the year before ----------
/// What goes over to the new year, `None` when it does not.
fn carried(kind: &str, l: &Line, year: i32) -> Option<Value> {
    let mut d = l.data.clone();
    match kind {
        "owner" => {}
        // The kinds of service go over, not what was done.
        "service" => {
            for k in ["from", "to", "times", "value", "excluded"] {
                d[k] = Value::Null;
            }
            d["targets"] = json!([]);
            d["confirmed"] = json!(false);
        }
        "staff" => {
            if l.date("left").is_some_and(|left| left <= day::base(year)) {
                return None;
            }
        }
        _ => return None,
    }
    Some(d)
}
pub fn from_last(c: &Connection, id: i64, kind: &str, replace: bool) -> Out<Value> {
    let r = report(c, id)?;
    let Some(last) = before(c, r.year)? else { return Err(user("error.no_last")) };
    let new: Vec<(Value, From)> = book(c, last.id)?.of(kind).filter_map(|l| carried(kind, l, r.year)).map(|d| (d, From { origin: "last", ..From::default() })).collect();
    if new.is_empty() {
        return Err(user("error.nothing_last"));
    }
    put_lines(c, id, kind, &new, replace)
}
/// A new report, or the one there is for the year: `{ id, existed }`.
pub fn create(c: &Connection, year: i32, carry: bool) -> Out<Value> {
    if !(2007..=day::today().format("%Y").to_string().parse().unwrap_or(2007)).contains(&year) {
        return Err(user("bad.year"));
    }
    if let Some(r) = of_year(c, year)? {
        return Ok(json!({ "id": r.id, "existed": true }));
    }
    let id = insert_report(c, year, false)?;
    if let Some(last) = before(c, year)?.filter(|_| carry) {
        let was = book(c, last.id)?;
        let from = From { origin: "last", ..From::default() };
        for f in FIELDS.iter().filter(|f| f.carry) {
            write_field(c, id, f.key, was.get(f.key), &from)?;
        }
        for kind in ["owner", "service", "staff"] {
            for d in was.of(kind).filter_map(|l| carried(kind, l, year)) {
                insert_line(c, id, kind, &d, &from)?;
            }
        }
    }
    db::bump(c)?;
    Ok(json!({ "id": id, "existed": false }))
}
