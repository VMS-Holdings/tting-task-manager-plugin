//! What an item was at each moment, what changed between two moments, and the one place where every change is written down.
use crate::app::Cx;
use crate::model::{self, id, lot_name, on, open_change, parsed, qty_text, rows, words};
use crate::sheet::{self, Cell};
use crate::{bom, docs};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

// ---------- the whole item at one moment ----------
pub fn file_of(cx: &Cx, doc: i64, n: Option<i64>) -> Rpc {
    let sql = "SELECT n, name, size, sha FROM files WHERE doc = ?1 AND n = ?2";
    let found = db::one(cx.c, sql, (doc, n), |r| {
        let name: String = r.get(1)?;
        Ok(json!({ "n": r.get::<_, i64>(0)?, "name": name, "size": r.get::<_, i64>(2)?, "sha": r.get::<_, String>(3)?, "ext": docs::ext(&name) }))
    })?;
    Ok(found.unwrap_or(Value::Null))
}

pub fn release_snap(cx: &Cx, rel: i64) -> Rpc {
    let snap: Option<String> = db::one(cx.c, "SELECT snap FROM releases WHERE id = ?1", [rel], |r| r.get(0))?;
    snap.map(|t| parsed(&t)).ok_or(user("error.gone"))
}

pub fn bom_rows(cx: &Cx, item: i64) -> Out<Vec<Value>> {
    let sql = "SELECT b.id, b.child, i.number, i.name, i.category, i.unit, b.qty, b.seq, b.refs, b.note, b.pin, coalesce(b.pin, i.rel),
               coalesce(p.rev, i.rev), coalesce(p.status, i.status), i.changed AND b.pin IS NULL
               FROM bom b JOIN items i ON i.id = b.child LEFT JOIN releases p ON p.id = b.pin WHERE b.parent = ?1 ORDER BY b.pos, b.id";
    Ok(db::all(cx.c, sql, [item], |r| {
        Ok(json!({ "key": r.get::<_, i64>(0)?, "item": r.get::<_, i64>(1)?, "number": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?,
            "category": r.get::<_, String>(4)?, "unit": r.get::<_, String>(5)?, "qty": r.get::<_, i64>(6)?, "seq": r.get::<_, String>(7)?,
            "refs": r.get::<_, String>(8)?, "note": r.get::<_, String>(9)?, "pin": r.get::<_, Option<i64>>(10)?, "rel": r.get::<_, Option<i64>>(11)?,
            "rev": r.get::<_, String>(12)?, "status": r.get::<_, String>(13)?, "changed": r.get::<_, bool>(14)? }))
    })?)
}

/// The item a drawing is of, by its names.
pub fn named(cx: &Cx, item: Option<i64>) -> Rpc {
    item.map_or(Ok(Value::Null), |d| model::item(cx, d).map(|d| json!({ "id": d.id, "number": d.number, "name": d.name })))
}

fn doc_rows(cx: &Cx, item: i64) -> Out<Vec<Value>> {
    let sql = "SELECT l.id, l.doc, d.number, d.name, l.pin, coalesce(l.pin, d.rel), coalesce(p.rev, d.rev), coalesce(p.status, d.status), d.file, p.snap, d.draws_rev, d.draws
               FROM links l JOIN items d ON d.id = l.doc LEFT JOIN releases p ON p.id = l.pin WHERE l.item = ?1 ORDER BY l.pos, l.id";
    type Row = (Value, i64, Option<i64>, Option<String>, Option<i64>);
    let found: Vec<Row> = db::all(cx.c, sql, [item], |r| {
        let row = json!({ "link": r.get::<_, i64>(0)?, "item": r.get::<_, i64>(1)?, "number": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?,
            "category": "doc", "unit": "ea", "draws_rev": r.get::<_, Option<String>>(10)?, "pin": r.get::<_, Option<i64>>(4)?, "rel": r.get::<_, Option<i64>>(5)?, "rev": r.get::<_, String>(6)?,
            "status": r.get::<_, String>(7)? });
        Ok((row, r.get(1)?, r.get(8)?, r.get(9)?, r.get(11)?))
    })?;
    let with_file = |(mut row, doc, n, pinned, draws): Row| {
        if let Some(snap) = pinned.map(|t| parsed(&t)) {
            for k in ["file", "draws", "draws_rev"] {
                row[k] = snap[k].clone();
            }
        } else {
            row["file"] = file_of(cx, doc, n)?;
            row["draws"] = named(cx, draws)?;
        }
        Ok(row)
    };
    found.into_iter().map(with_file).collect()
}

/// Everything needed to open and compare this moment later: the fields, the BOM with the version of every child, the drawings with their file.
pub fn snap(cx: &Cx, item: i64) -> Rpc {
    let i = model::item(cx, item)?;
    let draws = named(cx, i.draws)?;
    Ok(json!({ "number": i.number, "category": i.category, "name": i.name, "ext": i.ext, "descr": i.descr, "unit": i.unit, "weight": i.weight,
        "labels": i.labels, "status": i.status, "rev": i.rev, "photo": i.photo, "draws": draws, "draws_rev": i.draws_rev,
        "file": file_of(cx, item, i.file)?, "bom": bom_rows(cx, item)?, "docs": doc_rows(cx, item)? }))
}

/// The item as it was in a row of its history, or as it is now.
pub fn snap_at(cx: &Cx, item: i64, hist: Option<i64>) -> Rpc {
    let Some(hist) = hist else { return snap(cx, item) };
    let found: Option<String> = db::one(cx.c, "SELECT snap FROM history WHERE id = ?1 AND item = ?2", (hist, item), |r| r.get(0))?;
    found.map(|t| parsed(&t)).ok_or(user("error.gone"))
}

/// Rows of a part as one text each, in an order that does not depend on theirs.
fn bag(snap: &Value, part: &str, fields: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = rows(snap, part).iter().map(|r| fields.iter().map(|f| r[*f].to_string()).collect::<Vec<_>>().join("\n")).collect();
    all.sort_unstable();
    all
}

/// Whether the BOM and the file are the same, which is what a supplier builds from.
pub fn same_build(a: &Value, b: &Value) -> bool {
    let own = |s: &Value| (s["file"]["n"].clone(), bag(s, "bom", &["item", "qty", "seq", "refs", "note", "pin"]));
    own(a) == own(b)
}

/// Whether what the person decides about an item is the same. A child or drawing that moved on by itself does not count.
pub fn same(a: &Value, b: &Value) -> bool {
    let fields = ["category", "name", "ext", "descr", "unit", "weight", "labels", "photo"];
    fields.iter().all(|k| a[*k] == b[*k]) && a["draws"]["id"] == b["draws"]["id"] && same_build(a, b) && bag(a, "docs", &["item", "pin"]) == bag(b, "docs", &["item", "pin"])
}

// ---------- what changed ----------
const FIELDS: [&str; 12] = ["rev", "name", "status", "category", "ext", "descr", "unit", "weight", "labels", "photo", "draws", "file"];

/// The text of one field, `None` when it is empty. Codes such as `prod` or `ea` stay codes.
fn text(snap: &Value, field: &str) -> Option<String> {
    let v = &snap[field];
    let t = match field {
        "weight" => v.as_i64().map(qty_text)?,
        "labels" => v.as_array()?.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        "photo" => format!("#{}", v.as_str()?.get(..6)?),
        "draws" => format!("{} {}", v["number"].as_str()?, v["name"].as_str()?),
        "file" => v["name"].as_str()?.to_string(),
        _ => v.as_str()?.to_string(),
    };
    (!t.is_empty()).then_some(t)
}

fn cell(row: &Value, field: &str) -> Option<String> {
    let t = match field {
        "qty" => qty_text(row["qty"].as_i64()?),
        "pin" => row["pin"].as_i64().map(|_| row["rev"].as_str().unwrap_or_default().to_string())?,
        "file" => row["file"]["n"].as_i64()?.to_string(),
        _ => row[field].as_str()?.to_string(),
    };
    (!t.is_empty()).then_some(t)
}

/// Rows by what makes two of them the same line: the item, where it sits and its place. Equal ones are told apart by their order.
fn lines<'a>(snap: &'a Value, part: &str) -> Vec<(String, &'a Value)> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    rows(snap, part)
        .iter()
        .map(|r| {
            let key = format!("{}|{}|{}", r["item"], r["refs"].as_str().unwrap_or_default(), r["seq"].as_str().unwrap_or_default());
            let n = seen.entry(key.clone()).or_default();
            *n += 1;
            (format!("{key}|{n}"), r)
        })
        .collect()
}

fn line_name(prefix: &str, row: &Value) -> String {
    format!("{prefix}{} {}", row["number"].as_str().unwrap_or_default(), row["name"].as_str().unwrap_or_default())
}

type Pair<'a> = (Option<&'a Value>, Option<&'a Value>);

/// Lines of both moments beside each other. A line that only moved its place stays one line here.
fn beside<'a>(a: &'a Value, b: &'a Value, part: &str) -> Vec<Pair<'a>> {
    let (old, new) = (lines(a, part), lines(b, part));
    let before: HashMap<&String, &Value> = old.iter().map(|(k, r)| (k, *r)).collect();
    let after: HashSet<&String> = new.iter().map(|(k, _)| k).collect();
    let mut gone: Vec<&Value> = old.iter().filter(|(k, _)| !after.contains(k)).map(|(_, r)| *r).collect();
    let mut out: Vec<Pair> = vec![];
    for (key, row) in &new {
        let was = before.get(key).copied().or_else(|| gone.iter().position(|g| g["item"] == row["item"]).map(|at| gone.remove(at)));
        out.push((was, Some(row)));
    }
    out.extend(gone.into_iter().map(|g| (Some(g), None)));
    out
}

fn line_diffs(a: &Value, b: &Value, part: &str, prefix: &str, fields: &[&str], alone: &str) -> Vec<Value> {
    let say = |row: &Value, which: &[&str]| {
        let all: Vec<String> = which.iter().map(|f| cell(row, f).unwrap_or_else(|| "-".into())).collect();
        all.join(" · ")
    };
    let mut out = vec![];
    for pair in beside(a, b, part) {
        out.push(match pair {
            (Some(x), Some(y)) => {
                let moved: Vec<&str> = fields.iter().filter(|f| cell(x, f) != cell(y, f)).copied().collect();
                if moved.is_empty() {
                    continue;
                }
                json!({ "field": line_name(prefix, y), "old": say(x, &moved), "new": say(y, &moved) })
            }
            (Some(x), None) => json!({ "field": line_name(prefix, x), "old": say(x, &[alone]), "new": null }),
            (None, Some(y)) => json!({ "field": line_name(prefix, y), "old": null, "new": say(y, &[alone]) }),
            (None, None) => continue,
        });
    }
    out
}

/// What is different in `b`, as `Diff` rows.
pub fn diff(a: &Value, b: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for f in FIELDS {
        let (mut old, mut new) = (text(a, f), text(b, f));
        if f == "file" && old == new && a[f]["n"] != b[f]["n"] {
            let numbered = |t: Option<String>, s: &Value| t.map(|t| format!("{t} ({})", s[f]["n"]));
            (old, new) = (numbered(old, a), numbered(new, b));
        }
        if old != new {
            out.push(json!({ "field": f, "old": old, "new": new }));
        }
    }
    out.extend(line_diffs(a, b, "bom", "bom:", &["qty", "rev", "refs", "seq", "note", "pin"], "qty"));
    out.extend(line_diffs(a, b, "docs", "doc:", &["rev", "file", "pin"], "rev"));
    out
}

/// What changed from one release of an item to another. Without `from`, from the version before `to`; nothing when `to` was the first.
pub fn diff_of(cx: &Cx, item: i64, from: Option<i64>, to: i64) -> Out<Vec<Value>> {
    let before = "SELECT max(p.id) FROM releases p JOIN releases t ON t.id = ?2 WHERE p.item = ?1 AND p.id < t.id AND (p.rev <> t.rev OR p.status <> t.status)";
    let from = match from {
        Some(rel) => Some(rel),
        None => db::one(cx.c, before, (item, to), |r| r.get(0))?.flatten(),
    };
    from.map_or(Ok(vec![]), |from| Ok(diff(&release_snap(cx, from)?, &release_snap(cx, to)?)))
}

// ---------- writing down ----------
pub struct Mark<'a> {
    pub kind: &'a str,
    pub change: Option<i64>,
    pub rel: Option<i64>,
    pub memo: &'a str,
    /// Differences that are not in the item itself, such as from when a version is used.
    pub extra: Vec<Value>,
    pub log: Option<&'a str>,
}

impl Default for Mark<'_> {
    fn default() -> Self {
        Mark { kind: "edit", change: None, rel: None, memo: "", extra: vec![], log: Some("item_edit") }
    }
}

/// Writes down a change of an item: its history, its `v` and days, the log, and whether it differs from its last release.
/// `before` is `snap` from before the change, and nothing for a new item. An edit that changed nothing leaves no trace.
pub fn mark(cx: &Cx, item: i64, before: Option<&Value>, m: Mark) -> Out<i64> {
    let after = snap(cx, item)?;
    let i = model::item(cx, item)?;
    let mut diffs = before.map(|b| diff(b, &after)).unwrap_or_default();
    diffs.extend(m.extra);
    if m.kind == "edit" && diffs.is_empty() {
        return Ok(i.v);
    }
    let changed = match i.rel {
        Some(rel) => !same(&release_snap(cx, rel)?, &after),
        None => false,
    };
    let v = if before.is_some() { i.v + 1 } else { i.v };
    cx.c.execute("UPDATE items SET changed = ?2, updated = ?3, by = ?4, v = ?5 WHERE id = ?1", (item, changed, cx.at, cx.by, v))?;
    cx.c.prepare_cached(
        "INSERT INTO history (item, at, by, kind, change, rel, rev, status, changed, memo, diffs, snap, v) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?
    .execute(plugin_kit::rusqlite::params![
        item, cx.at, cx.by, m.kind, m.change, m.rel, i.rev, i.status, changed, m.memo, json!(diffs).to_string(), after.to_string(), v
    ])?;
    if let Some(what) = m.log {
        log(cx, what, About { item: Some(item), name: &i.name, number: &i.rev, memo: m.memo, ..About::default() })?;
    }
    Ok(v)
}

/// Marks an item around `work`, which changes it.
pub fn edit(cx: &Cx, item: i64, m: Mark, work: impl FnOnce() -> Out<()>) -> Out<i64> {
    let before = snap(cx, item)?;
    work()?;
    mark(cx, item, Some(&before), m)
}

#[derive(Default)]
pub struct About<'a> {
    pub change: Option<i64>,
    pub item: Option<i64>,
    pub lot: Option<i64>,
    pub delivery: Option<i64>,
    pub name: &'a str,
    pub number: &'a str,
    pub memo: &'a str,
}

pub fn log(cx: &Cx, what: &str, a: About) -> Out<()> {
    cx.c.prepare_cached(
        "INSERT INTO log (at, by, what, change, item, lot, delivery, name, number, memo, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?
    .execute(plugin_kit::rusqlite::params![cx.at, cx.by, what, a.change, a.item, a.lot, a.delivery, a.name, a.number, a.memo, cx.sample])?;
    Ok(())
}

// ---------- changes, lots, suppliers and deliveries ----------
#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Items,
    Changes,
    Lots,
    Suppliers,
    Deliveries,
}

/// Stands for the person among approvers, whose name is only put in when it is read.
const ME: &str = "{ME}";

impl Tab {
    fn table(self) -> &'static str {
        match self {
            Tab::Items => "items",
            Tab::Changes => "changes",
            Tab::Lots => "lots",
            Tab::Suppliers => "suppliers",
            Tab::Deliveries => "deliveries",
        }
    }

    /// Its fields as `field, text` rows.
    fn sql(self) -> &'static str {
        match self {
            Tab::Items => "SELECT '', '' WHERE ?1 IS NULL",
            Tab::Changes => {
                "SELECT 'name', name FROM changes WHERE id = ?1 UNION ALL SELECT 'descr', descr FROM changes WHERE id = ?1
                 UNION ALL SELECT 'kind', kind FROM changes WHERE id = ?1 UNION ALL SELECT 'mode', mode FROM changes WHERE id = ?1
                 UNION ALL SELECT 'state', state || CASE result WHEN 'none' THEN '' ELSE ' ' || result END FROM changes WHERE id = ?1
                 UNION ALL SELECT 'start', coalesce(starts, '') FROM changes WHERE id = ?1 UNION ALL SELECT 'end', coalesce(ends, '') FROM changes WHERE id = ?1
                 UNION ALL SELECT 'lot', coalesce(lot, '') FROM changes WHERE id = ?1
                 UNION ALL SELECT 'bom:' || i.number || ' ' || i.name, l.next_status || ' ' || l.next_rev FROM change_lines l JOIN items i ON i.id = l.item WHERE l.change = ?1 AND l.auto = 0
                 UNION ALL SELECT 'approvers', coalesce(group_concat(CASE me WHEN 1 THEN '{ME}' ELSE name END || coalesce(' ' || decision, ''), ', '), '') FROM approvers WHERE change = ?1
                 UNION ALL SELECT 'suppliers', coalesce(group_concat(s.name, ', '), '') FROM change_suppliers x JOIN suppliers s ON s.id = x.supplier WHERE x.change = ?1"
            }
            Tab::Lots => {
                "SELECT 'due', due FROM lots WHERE id = ?1 UNION ALL SELECT 'run', qty FROM lots WHERE id = ?1 UNION ALL SELECT 'labels', labels FROM lots WHERE id = ?1
                 UNION ALL SELECT 'note', note FROM lots WHERE id = ?1 UNION ALL SELECT 'state', state FROM lots WHERE id = ?1"
            }
            Tab::Suppliers => {
                "SELECT 'name', name FROM suppliers WHERE id = ?1 UNION ALL SELECT 'person', person FROM suppliers WHERE id = ?1
                 UNION ALL SELECT 'mail', mail FROM suppliers WHERE id = ?1 UNION ALL SELECT 'phone', phone FROM suppliers WHERE id = ?1
                 UNION ALL SELECT 'note', note FROM suppliers WHERE id = ?1 UNION ALL SELECT 'ended', CASE ended WHEN 1 THEN '1' ELSE '' END FROM suppliers WHERE id = ?1"
            }
            Tab::Deliveries => {
                "SELECT 'reply_due', coalesce(reply_due, '') FROM deliveries WHERE id = ?1 UNION ALL SELECT 'message', message FROM deliveries WHERE id = ?1
                 UNION ALL SELECT 'sent', count(*) FROM sends WHERE delivery = ?1
                 UNION ALL SELECT 'bom:' || i.number || ' ' || i.name, r.rev || coalesce((SELECT ' ' || group_concat(CASE a.kind WHEN 'confirmed' THEN 'latest' ELSE a.kind END, ' ') FROM acks a WHERE a.line = l.id AND a.undone IS NULL), '')
                   FROM delivery_lines l JOIN items i ON i.id = l.item JOIN releases r ON r.id = l.rel WHERE l.delivery = ?1"
            }
        }
    }
}

/// Writes down that a change, lot, supplier or delivery was made (`new`) or edited, and gives its `v`.
pub fn touch(cx: &Cx, tab: Tab, id: i64, new: bool) -> Out<i64> {
    let t = tab.table();
    if !new {
        cx.c.execute(&format!("UPDATE {t} SET v = v + 1 WHERE id = ?1"), [id])?;
        if matches!(tab, Tab::Changes | Tab::Lots) {
            cx.c.execute(&format!("UPDATE {t} SET updated = ?2 WHERE id = ?1"), (id, cx.at))?;
        }
    }
    let said: Vec<(String, String)> = db::all(cx.c, tab.sql(), [id], |r| Ok((r.get(0)?, as_text(r.get(1)?))))?;
    let v = db::count(cx.c, &format!("SELECT v FROM {t} WHERE id = ?1"), [id])?;
    cx.c.execute("INSERT OR REPLACE INTO edits (tab, id, v, by, said) VALUES (?1, ?2, ?3, ?4, ?5)", (t, id, v, cx.by, json!(said).to_string()))?;
    Ok(v)
}

fn as_text(v: plugin_kit::rusqlite::types::Value) -> String {
    use plugin_kit::rusqlite::types::Value as Sql;
    match v {
        Sql::Text(t) if t.starts_with('[') => words(&model::labels(&parsed(&t))),
        Sql::Text(t) => t,
        Sql::Integer(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A kept text in the person's language, word by word where it is made of codes.
fn said_text(cx: &Cx, tab: Tab, field: &str, text: &str) -> String {
    let word = |group: &str, w: &str| {
        let key = format!("{group}.{w}");
        Some(cx.t(&key, &[])).filter(|t| *t != key).unwrap_or_else(|| w.to_string())
    };
    let all = |group: &str| text.split(' ').map(|w| word(group, w)).collect::<Vec<_>>().join(" ");
    match (tab, field) {
        (Tab::Changes, "kind" | "state") => all("eco"),
        (Tab::Lots, "state") => all("lotstate"),
        (Tab::Changes, "mode") => word("change", &format!("mode_{text}")),
        (Tab::Changes, "approvers") => text.replace(ME, &crate::home::my_name(cx).unwrap_or_default()),
        (Tab::Changes, f) if f.starts_with("bom:") => all("status"),
        (Tab::Deliveries, f) if f.starts_with("bom:") => all("pair"),
        _ => text.to_string(),
    }
}

fn said_diffs(cx: &Cx, tab: Tab, id: i64, from: i64, to: i64) -> Out<(String, Vec<Value>)> {
    let at = |v: i64| -> Out<(String, Vec<(String, String)>)> {
        let sql = "SELECT by, said FROM edits WHERE tab = ?1 AND id = ?2 AND v = ?3";
        let found: Option<(String, String)> = db::one(cx.c, sql, (tab.table(), id, v), |r| Ok((r.get(0)?, r.get(1)?)))?;
        let (by, said) = found.unwrap_or_default();
        let pair = |p: &Value| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string()));
        Ok((by, parsed(&said).as_array().into_iter().flatten().filter_map(pair).collect()))
    };
    let ((_, old), (by, new)) = (at(from)?, at(to)?);
    let get = |all: &[(String, String)], k: &str| all.iter().find(|x| x.0 == k).map(|x| x.1.clone()).filter(|t| !t.is_empty());
    let mut fields: Vec<&String> = new.iter().chain(&old).map(|x| &x.0).collect();
    let mut seen = HashSet::new();
    fields.retain(|f| seen.insert(*f));
    let moved = fields.into_iter().filter(|f| get(&old, f) != get(&new, f));
    let say = |all: &[(String, String)], f: &str| get(all, f).map(|t| said_text(cx, tab, f, &t));
    Ok((by, moved.map(|f| json!({ "field": f, "old": say(&old, f), "new": say(&new, f) })).collect()))
}

fn item_diffs(cx: &Cx, item: i64, from: i64) -> Out<(String, Vec<Value>)> {
    let snap_of = |sql: &str, v: i64| -> Out<Option<(String, String)>> { Ok(db::one(cx.c, sql, (item, v), |r| Ok((r.get(0)?, r.get(1)?)))?) };
    let was = snap_of("SELECT by, snap FROM history WHERE item = ?1 AND v <= ?2 ORDER BY id DESC LIMIT 1", from)?;
    let last = snap_of("SELECT by, snap FROM history WHERE item = ?1 AND v >= ?2 ORDER BY id DESC LIMIT 1", from)?;
    let by = last.map_or_else(|| "me".into(), |x| x.0);
    let Some((_, was)) = was else { return Ok((by, vec![])) };
    Ok((by, diff(&parsed(&was), &snap(cx, item)?)))
}

/// The answer to an edit made on something that is no longer what the screen showed. `None`: go on.
pub fn stale(cx: &Cx, tab: Tab, id: i64, a: &Value) -> Out<Option<Value>> {
    let now: Option<i64> = db::one(cx.c, &format!("SELECT v FROM {} WHERE id = ?1", tab.table()), [id], |r| r.get(0))?;
    let Some(opened) = a["v"].as_i64() else { return if now.is_some() { Ok(None) } else { Err(user("error.gone")) } };
    let Some(now) = now else {
        return Ok(Some(json!({ "conflict": { "v": null, "gone": true, "by": "me", "diffs": [], "locked": null } })));
    };
    let locked = if tab == Tab::Items && open_change(cx, id)?.is_some() { model::brief(cx, id)?["lock"].clone() } else { Value::Null };
    if on(a, "force") || now == opened && locked.is_null() {
        return Ok(None);
    }
    let (by, diffs) = match tab {
        Tab::Items => item_diffs(cx, id, opened)?,
        _ => said_diffs(cx, tab, id, opened, now)?,
    };
    Ok(Some(json!({ "conflict": { "v": now, "gone": false, "by": by, "diffs": diffs, "locked": locked } })))
}

// ---------- reading ----------
pub fn change_ref(cx: &Cx, change: Option<i64>) -> Rpc {
    let found = db::one(cx.c, "SELECT number FROM changes WHERE id = ?1", [change], |r| r.get::<_, String>(0))?;
    Ok(found.map_or(Value::Null, |number| json!({ "id": change, "number": number })))
}

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let item = id(a, "id")?;
    model::item(cx, item)?;
    let sql = "SELECT h.id, h.at, h.by, h.kind, c.id, c.number, h.rel, h.rev, h.status, h.changed, h.memo, h.diffs
               FROM history h LEFT JOIN changes c ON c.id = h.change WHERE h.item = ?1 ORDER BY h.id DESC";
    let mut out: Vec<Value> = db::all(cx.c, sql, [item], |r| {
        let change: Option<(i64, String)> = r.get::<_, Option<i64>>(4)?.zip(r.get(5)?);
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "by": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?,
            "change": change.map(|(id, number)| json!({ "id": id, "number": number })), "rel": r.get::<_, Option<i64>>(6)?,
            "rev": r.get::<_, String>(7)?, "status": r.get::<_, String>(8)?, "changed": r.get::<_, bool>(9)?, "memo": r.get::<_, String>(10)?,
            "diffs": parsed(&r.get::<_, String>(11)?), "under": null }))
    })?;
    let mut head = Value::Null;
    for row in &mut out {
        if row["kind"] == "release" || head.is_null() {
            head = row["id"].clone();
        } else {
            row["under"] = head.clone();
        }
    }
    Ok(json!({ "rows": out }))
}

/// How the columns of one line differ.
fn state_of(values: &[Value]) -> &'static str {
    let same = values.windows(2).all(|w| w[0] == w[1]);
    match (values.len(), same) {
        (_, true) => "same",
        (2, _) if values[0].is_null() => "added",
        (2, _) if values[1].is_null() => "removed",
        (2, _) => "changed",
        _ => "differs",
    }
}

fn cells(pairs: Vec<(&str, Option<String>)>) -> Value {
    let all: Vec<Value> = pairs.into_iter().filter_map(|(f, t)| Some(json!({ "field": f, "text": t? }))).collect();
    if all.is_empty() { Value::Null } else { json!(all) }
}

fn compare_fields(cx: &Cx, snaps: &[Value]) -> Vec<Value> {
    let mut rest = FIELDS[3..].to_vec();
    rest.sort_by_key(|f| cx.t(&format!("field.{f}"), &[]));
    let row = |f: &str| {
        let shown = |s: &Value| if f == "file" { s[f]["n"].as_i64().map(|n| format!("{n} · {}", text(s, f).unwrap_or_default())) } else { text(s, f) };
        let values: Vec<Value> = snaps.iter().map(|s| cells(vec![(f, shown(s))])).collect();
        (!values.iter().all(Value::is_null)).then(|| json!({ "key": f, "label": f, "sub": "", "state": state_of(&values), "values": values }))
    };
    FIELDS[..3].iter().copied().chain(rest).filter_map(row).collect()
}

fn compare_lines(snaps: &[Value], part: &str, fields: &[&str], alone: &[&str]) -> Vec<Value> {
    let cols: Vec<HashMap<String, &Value>> = snaps.iter().map(|s| lines(s, part).into_iter().collect()).collect();
    let mut keys: Vec<String> = vec![];
    let mut seen = HashSet::new();
    for (key, _) in snaps.iter().flat_map(|s| lines(s, part)) {
        if seen.insert(key.clone()) {
            keys.push(key);
        }
    }
    let row = |key: String| {
        let found: Vec<Option<&Value>> = cols.iter().map(|c| c.get(&key).copied()).collect();
        let shape = |which: &[&str]| -> Vec<Value> {
            let one = |r: &Option<&Value>| r.map_or(Value::Null, |r| json!(which.iter().filter_map(|f| Some(json!({ "field": f, "text": cell(r, f)? }))).collect::<Vec<_>>()));
            found.iter().map(one).collect()
        };
        let state = state_of(&shape(fields));
        let here: Vec<&Value> = found.iter().flatten().copied().collect();
        let moved: Vec<&str> = fields.iter().filter(|f| here.windows(2).any(|w| cell(w[0], f) != cell(w[1], f))).copied().collect();
        let first = here[0];
        let place = [cell(first, "refs"), cell(first, "seq").map(|q| format!("#{q}"))];
        json!({ "key": key, "label": line_name("", first), "sub": place.into_iter().flatten().collect::<Vec<_>>().join(" "), "state": state,
            "values": shape(if moved.is_empty() { alone } else { &moved }) })
    };
    keys.into_iter().map(row).collect()
}

pub fn compare(cx: &Cx, a: &Value) -> Rpc {
    let refs = rows(a, "refs");
    if !(2..=5).contains(&refs.len()) {
        return Err(user("error.compare"));
    }
    let (mut cols, mut snaps) = (vec![], vec![]);
    for r in refs {
        let (item, hist) = (id(r, "item")?, r["hist"].as_i64());
        let snap = snap_at(cx, item, hist)?;
        let sql = "SELECT at, changed FROM history WHERE id = ?1";
        let then: Option<(i64, bool)> = db::one(cx.c, sql, [hist], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let i = model::item(cx, item)?;
        let (at, changed) = then.unwrap_or((i.updated, i.changed));
        cols.push(json!({ "item": model::brief(cx, item)?, "hist": hist, "rev": snap["rev"], "changed": changed, "at": at }));
        snaps.push(snap);
    }
    Ok(json!({ "cols": cols, "fields": compare_fields(cx, &snaps), "docs": compare_lines(&snaps, "docs", &["rev", "file", "pin"], &["rev", "file"]),
        "bom": compare_lines(&snaps, "bom", &["qty", "rev", "note", "pin"], &["qty"]) }))
}

// ---------- files for a spreadsheet ----------
fn head(cx: &Cx, fields: &[&str]) -> Vec<Cell> {
    fields.iter().map(|f| Cell::Head(cx.t(&format!("field.{f}"), &[]))).collect()
}

fn text_cell(v: &Value) -> Cell {
    Cell::Text(v.as_str().unwrap_or_default().to_string())
}

fn amount(v: &Value) -> Cell {
    v.as_str().and_then(|t| t.parse().ok()).map_or_else(|| Cell::Text("-".into()), Cell::Num)
}

/// A version that is not fixed has a `*`.
fn rev_cell(rev: &Value, item: &Value, pinned: bool) -> Cell {
    let open = !pinned && (item["last"].is_null() || item["changed"] == true);
    let rev = rev.as_str().filter(|r| !r.is_empty()).unwrap_or("-");
    Cell::Text(format!("{rev}{}", if open { "*" } else { "" }))
}

pub fn bom_sheet(cx: &Cx, tree: &Value, indent: bool) -> Vec<Vec<Cell>> {
    let mut out = vec![head(cx, &["level", "number", "name", "qty", "unit", "rev", "status", "refs", "seq", "note"])];
    out.extend(rows(tree, "rows").iter().map(|r| {
        let item = &r["item"];
        let level = r["level"].as_i64().unwrap_or(1);
        let number = item["number"].as_str().unwrap_or_default();
        let pad = if indent { "    ".repeat(level as usize - 1) } else { String::new() };
        let code = |group: &str| Cell::Text(cx.t(&format!("{group}.{}", item[group].as_str().unwrap_or_default()), &[]));
        vec![
            Cell::Num(level as f64),
            Cell::Text(format!("{pad}{number}")),
            text_cell(&item["name"]),
            amount(&r["qty"]),
            code("unit"),
            rev_cell(&r["rev"], item, !r["pin"].is_null()),
            code("status"),
            text_cell(&r["refs"]),
            text_cell(&r["seq"]),
            text_cell(&r["note"]),
        ]
    }));
    out
}

fn rollup_sheet(cx: &Cx, all: &Value) -> Vec<Vec<Cell>> {
    let mut out = vec![head(cx, &["number", "name", "qty", "unit", "rev"])];
    out.extend(rows(all, "rows").iter().map(|r| {
        let item = &r["item"];
        let unit = cx.t(&format!("unit.{}", item["unit"].as_str().unwrap_or_default()), &[]);
        vec![text_cell(&item["number"]), text_cell(&item["name"]), amount(&r["qty"]), Cell::Text(unit), rev_cell(&r["rev"], item, false)]
    }));
    out
}

/// A `Diff` in the person's language.
pub fn diff_text(cx: &Cx, d: &Value) -> String {
    let field = d["field"].as_str().unwrap_or_default();
    let label = field.split_once(':').map_or_else(|| cx.t(&format!("field.{field}"), &[]), |(_, name)| name.to_string());
    let value = |v: &Value| match (field, v.as_str()) {
        (_, None) => "-".into(),
        ("status" | "category" | "unit", Some(code)) => cx.t(&format!("{field}.{code}"), &[]),
        ("lot", Some(n)) => n.parse().map_or_else(|_| n.to_string(), lot_name),
        (_, Some(t)) => t.to_string(),
    };
    format!("{label}: {} → {}", value(&d["old"]), value(&d["new"]))
}

fn history_sheet(cx: &Cx, all: &Value) -> Vec<Vec<Cell>> {
    let mut out = vec![head(cx, &["day", "by", "rev", "status", "change", "memo", "what"])];
    out.extend(rows(all, "rows").iter().map(|r| {
        let diffs: Vec<String> = rows(r, "diffs").iter().map(|d| diff_text(cx, d)).collect();
        let rev = r["rev"].as_str().filter(|x| !x.is_empty()).unwrap_or("-");
        vec![
            Cell::Text(model::day_of(r["at"].as_i64().unwrap_or(0))),
            Cell::Text(cx.t(&format!("common.{}", s(r, "by")), &[])),
            Cell::Text(format!("{rev}{}", if on(r, "changed") { "*" } else { "" })),
            Cell::Text(cx.t(&format!("status.{}", s(r, "status")), &[])),
            text_cell(&r["change"]["number"]),
            text_cell(&r["memo"]),
            Cell::Text(diffs.join("\n")),
        ]
    }));
    out
}

pub fn export(cx: &Cx, a: &Value) -> Rpc {
    let item = model::item(cx, id(a, "id")?)?;
    let what = s(a, "what");
    let table = match what.as_str() {
        "tree" | "flat" => bom_sheet(cx, &bom::tree(cx, a)?, what == "tree"),
        "rollup" => rollup_sheet(cx, &bom::rollup(cx, a)?),
        "history" => history_sheet(cx, &list(cx, a)?),
        _ => return Err(user("error.gone")),
    };
    let title = cx.t(&format!("outfile.{what}"), &[]);
    let bytes = sheet::write(&[(title.clone(), table)])?;
    Ok(json!({ "files": [docs::hand_out(&cx.env, &format!("{}_{}_{title}.xlsx", item.number, item.name), &bytes)?] }))
}
