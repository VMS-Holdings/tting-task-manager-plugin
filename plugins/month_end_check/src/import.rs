//! Rows out of a table: each is read, held against what is there, shown, and saved the same way once more.
use crate::change::{Change, is_closed};
use crate::close;
use crate::columns::{self, Shape, choice, lacks, yes};
use crate::link;
use crate::read::{self, Order};
use crate::rows::{self, Field, Get, Kind, Names, Row, direction, load, row, table};
use crate::save;
use crate::sheet::{ROWS, Sheet};
use crate::words::Say;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::tell;
use plugin_kit::{db, now_ms};
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Line {
    /// Counted from the head, which is 0.
    pub line: usize,
    pub state: &'static str,
    /// By the columns of the table, for the screen.
    values: Row,
    errors: Map<String, Value>,
    was: Option<Row>,
    month: Option<String>,
    /// What is saved.
    row: Row,
    id: Option<i64>,
}

pub struct Checked {
    pub kind: &'static str,
    pub lines: Vec<Line>,
    over: HashSet<usize>,
    /// The table has its newest row on top.
    newest_first: bool,
}

struct Reader<'a> {
    say: Say<'a>,
    shape: &'static Shape,
    columns: Vec<(usize, String)>,
    open: String,
    day_first: bool,
    hours: bool,
    by_no: HashMap<String, i64>,
    by_name: HashMap<String, Vec<i64>>,
}

type Cells<'a> = HashMap<&'a str, String>;

impl Reader<'_> {
    fn has(&self, field: &str) -> bool {
        self.columns.iter().any(|(_, f)| f == field)
    }

    /// One cell as it is stored, or the name of what is wrong with it.
    fn cell(&self, field: &Field, text: &str) -> Result<Value, &'static str> {
        let kind = self.shape.kind;
        let won = |least: i64| read::won(text).filter(|n| *n >= least).map(Value::from).ok_or("bad_amount");
        match field.kind {
            Kind::Text(most) if text.chars().count() > most => Err("too_long"),
            Kind::Day => read::date(text, &self.open, self.day_first).map(|(d, _)| json!(d)).ok_or("bad_date"),
            Kind::Clock => read::clock(text).map(Value::from).ok_or("bad_date"),
            Kind::Month => read::month(text, &self.open).map(Value::from).ok_or("bad_date"),
            Kind::Won(least) | Kind::WonOrNone(least) => won(least),
            Kind::Number => won(i64::MIN),
            Kind::Minutes => read::minutes(text, self.hours).filter(|n| (0..=60_000).contains(n)).map(Value::from).ok_or("bad_minutes"),
            Kind::One(all) => choice(&self.say, kind, field.name, text, all).map(Value::from).ok_or("bad_value"),
            Kind::Flag => yes(&self.say, field.name, text).map(Value::from).ok_or("bad_value"),
            Kind::Project if text.chars().count() > 60 => Err("too_long"),
            _ => Ok(json!(text)),
        }
    }

    fn read(&self, cells: &Cells) -> (Row, Map<String, Value>) {
        let (mut r, mut errors) = (Row::new(), Map::new());
        let text = |f: &str| cells.get(f).map_or("", String::as_str);
        let fields = table(self.shape.kind).map(|t| t.fields).unwrap_or_default();
        for field in fields.iter().filter(|f| self.has(f.name) && !text(f.name).is_empty()) {
            match self.cell(field, text(field.name)) {
                Ok(v) => drop(r.insert(field.name.into(), v)),
                Err(why) => drop(errors.insert(field.name.into(), json!(why))),
            }
        }
        match self.shape.kind {
            "share_entries" => self.entry(cells, &mut r, &mut errors),
            "bank_txs" => self.tx(cells, &mut r, &mut errors),
            "vouchers" if !self.has("dir") || text("dir").is_empty() => drop(r.insert("dir".into(), json!(direction(r.s("debit"), r.s("credit"))))),
            "card_payments" => {
                // A cancelled payment comes as a line of its own with a minus.
                if let Some(n) = read::won(text("amount")).filter(|n| *n < 0) {
                    errors.remove("amount");
                    r.insert("amount".into(), json!(0));
                    r.insert("cancelled".into(), json!(-n));
                } else if let Some(n) = read::won(text("cancelled")).filter(|n| *n < 0) {
                    errors.remove("cancelled");
                    r.insert("cancelled".into(), json!(-n));
                }
                if r.oi("amount") == Some(0) && r.i("cancelled") == 0 {
                    errors.entry("amount").or_insert(json!("bad_amount"));
                }
            }
            "allocations" => {
                if r.oi("amount") == Some(0) {
                    errors.insert("amount".into(), json!("bad_amount"));
                }
                r.entry("month").or_insert(json!(self.open));
            }
            _ => {}
        }
        for need in self.shape.needs {
            let all: Vec<&str> = need.split('|').collect();
            if all.iter().all(|f| text(f).is_empty())
                && let Some(f) = all.iter().find(|f| self.has(f))
            {
                errors.insert(f.to_string(), json!("missing"));
            }
        }
        (r, errors)
    }

    fn entry(&self, cells: &Cells, r: &mut Row, errors: &mut Map<String, Value>) {
        let text = |f: &str| cells.get(f).map_or("", String::as_str);
        // A minus is money that went back.
        if let Some(n) = read::won(text("amount")).filter(|n| *n < 0 && !r.contains_key("kind")) {
            errors.remove("amount");
            r.insert("amount".into(), json!(-n));
            r.insert("kind".into(), json!("refund"));
        }
        r.entry("kind").or_insert(json!("pay"));
        let date = r.s("date").to_string();
        if !date.is_empty() {
            r.insert("month".into(), json!(read::month_of(&date)));
        } else if !errors.contains_key("date") && !errors.contains_key("month") {
            r.entry("month").or_insert(json!(self.open));
        }
        let (no, name) = (text("member_no"), text("member_name"));
        let found = if no.is_empty() {
            self.by_name.get(&read::tight(name)).and_then(|all| if let [one] = all[..] { Some(one) } else { None })
        } else {
            self.by_no.get(&read::half(no).to_uppercase()).copied()
        };
        match found {
            Some(id) => drop(r.insert("member".into(), json!(id))),
            None if no.is_empty() && name.is_empty() => {}
            None => drop(errors.insert(if no.is_empty() { "member_name" } else { "member_no" }.into(), json!("no_member"))),
        }
    }

    fn tx(&self, cells: &Cells, r: &mut Row, errors: &mut Map<String, Value>) {
        let text = |f: &str| cells.get(f).map_or("", String::as_str);
        if r.s("time").is_empty()
            && let Some((_, time)) = read::date(text("date"), &self.open, self.day_first).filter(|(_, t)| !t.is_empty())
        {
            r.insert("time".into(), json!(time));
        }
        let mut side = |dir: &'static str| match text(dir) {
            "" | "-" => None,
            t => match read::won(t) {
                Some(0) => None,
                Some(n) if n > 0 => Some((dir, n)),
                _ => {
                    errors.insert(dir.into(), json!("bad_amount"));
                    None
                }
            },
        };
        let found = match (side("in"), side("out")) {
            (Some(_), Some(_)) => {
                errors.insert("out".into(), json!("bad_value"));
                None
            }
            (a, b) => a.or(b),
        };
        if let Some((dir, n)) = found {
            errors.remove("amount");
            r.insert("dir".into(), json!(dir));
            r.insert("amount".into(), json!(n));
        } else if let Some(n) = read::won(text("amount")).filter(|n| *n != 0) {
            errors.remove("amount");
            r.entry("dir").or_insert(json!(if n < 0 { "out" } else { "in" }));
            r.insert("amount".into(), json!(n.abs()));
        } else if ["in", "out", "amount"].iter().all(|f| !errors.contains_key(*f))
            && let Some(f) = ["in", "out", "amount"].iter().find(|f| self.has(f))
        {
            errors.insert(f.to_string(), json!(if ["in", "out", "amount"].iter().all(|f| text(f).is_empty()) { "missing" } else { "bad_amount" }));
        }
    }

    /// The values under the names of the table's own columns.
    fn shown(&self, cells: &Cells, r: &Row, errors: &Map<String, Value>) -> Row {
        let mut out = Row::new();
        for (_, f) in &self.columns {
            let raw = json!(cells.get(f.as_str()).cloned().unwrap_or_default());
            let v = match f.as_str() {
                _ if errors.contains_key(f) => raw,
                "in" | "out" => read::won(cells.get(f.as_str()).map_or("", String::as_str)).filter(|n| *n != 0).map_or(json!(""), Value::from),
                f if r.contains_key(f) => r[f].clone(),
                _ => raw,
            };
            out.insert(f.clone(), v);
        }
        out
    }
}

/// How a row reads as one text, to find the same row again. `was`: the values before it was corrected.
fn print(names: &Names, shape: &Shape, fields: &[&str], r: &Row, was: Option<&HashMap<String, String>>) -> String {
    let one = |f: &&str| was.and_then(|w| w.get(*f).cloned()).unwrap_or_else(|| names.shown(shape.kind, f, r.get(*f).unwrap_or(&Value::Null)));
    fields.iter().map(one).collect::<Vec<_>>().join("\u{1f}")
}

/// What each corrected row was when it came.
fn originals(c: &Connection, org: i64, table: &str) -> Out<HashMap<i64, HashMap<String, String>>> {
    let mut out: HashMap<i64, HashMap<String, String>> = HashMap::new();
    for (id, field, was) in db::all(c, "SELECT row, field, was FROM corrections WHERE org = ?1 AND tbl = ?2 ORDER BY id", (org, table), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        out.entry(id).or_default().entry(field).or_insert(was);
    }
    Ok(out)
}

/// Earlier values of a column that names a row, oldest first. A file still has the name from before.
fn formers(c: &Connection, org: i64, table: &str, field: &str) -> Out<Vec<(i64, String)>> {
    let sql = format!("SELECT x.row, x.was FROM corrections x JOIN {table} t ON t.id = x.row WHERE x.org = ?1 AND x.tbl = ?2 AND x.field = ?3 AND x.was <> t.{field} ORDER BY x.id");
    Ok(db::all(c, &sql, (org, table, field), |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// What a row of an earlier name is called now. A name that is in use again means the row that has it now.
fn renamed(formers: &[(i64, String)], now: &HashMap<i64, String>) -> HashMap<String, String> {
    let taken: HashSet<&String> = now.values().collect();
    formers.iter().filter(|(_, was)| !taken.contains(was)).filter_map(|(id, was)| Some((was.clone(), now.get(id)?.clone()))).collect()
}

/// A row as the storage fills it when a column is left out.
fn defaults(kind: &str) -> Row {
    row(match kind {
        "share_entries" => json!({ "date": "" }),
        "bank_txs" => json!({ "time": "", "payer": "", "memo": "", "balance": null, "mark": "" }),
        "vouchers" => json!({ "summary": "", "debit": "", "credit": "", "approval_no": "" }),
        "card_payments" => json!({ "store": "", "cancelled": 0 }),
        "allocations" => json!({ "approval_no": "", "allowed": "unknown", "used_for": "" }),
        "services" => json!({ "minutes": null, "signed": false, "cancelled": false, "journal_at": "", "journal": "" }),
        _ => json!({}),
    })
}

pub fn check(c: &Connection, say: Say, sheets: &[Sheet], org: i64, open: &str, a: &Value) -> Out<Checked> {
    let sheet = &sheets[columns::sheet_at(sheets, &a["sheet"])?];
    let kind = s(a, "kind");
    let shape = columns::shape(&kind).ok_or_else(|| tell("`kind` must be one of: members, share_entries, bank_txs, vouchers, approvals, card_payments, allocations, projects, services"))?;
    let header = a["header"].as_u64().unwrap_or(0) as usize;
    let chosen = columns::chosen(shape, &a["columns"])?;
    let have: Vec<&str> = chosen.iter().map(|(_, f)| f.as_str()).collect();
    let lacking = lacks(shape, &have);
    if !lacking.is_empty() {
        return Err(tell(format!("`columns` has no column for: {}. Nothing was read.", lacking.join(", "))));
    }
    let filled: Vec<(usize, &Vec<String>)> = sheet.rows.iter().enumerate().skip(header + 1).filter(|(_, r)| r.iter().any(|x| !x.is_empty())).map(|(n, r)| (n - header, r)).collect();
    if filled.len() > ROWS {
        return Err(user("error.file_rows"));
    }
    if filled.is_empty() {
        return Err(user("error.file_empty"));
    }
    let names = Names::load(c, org)?;
    let mut by_name: HashMap<String, Vec<i64>> = HashMap::new();
    for (id, (_, name)) in &names.members {
        by_name.entry(read::tight(name)).or_default().push(*id);
    }
    let mut by_no: HashMap<String, i64> = names.members.iter().map(|(id, (no, _))| (read::half(no).to_uppercase(), *id)).collect();
    for (id, no) in formers(c, org, "members", "no")? {
        by_no.entry(read::half(&no).to_uppercase()).or_insert(id);
    }
    let mut once: HashMap<String, Vec<i64>> = HashMap::new();
    for (id, name) in formers(c, org, "members", "name")? {
        let all = once.entry(read::tight(&name)).or_default();
        if !all.contains(&id) {
            all.push(id);
        }
    }
    for (name, all) in once {
        by_name.entry(name).or_insert(all);
    }
    let day_first = a["day_first"].as_bool().unwrap_or_else(|| columns::day_order(sheet, header, &chosen) == Order::DayFirst);
    let reader = Reader {
        hours: chosen.iter().find(|(_, f)| f == "minutes").is_some_and(|(at, _)| columns::in_hours(sheet, header, *at)),
        say,
        shape,
        columns: chosen,
        open: open.into(),
        day_first,
        by_no,
        by_name,
    };

    // The same row twice in a file is two rows, so each row that is there answers for one line only.
    let keyed = match shape.kind {
        "members" | "approvals" => Some("no"),
        "projects" => Some("name"),
        _ => None,
    };
    let there = load(c, shape.kind, "WHERE org = ?1", [org])?;
    let mut before = originals(c, org, shape.kind)?;
    let old_projects = formers(c, org, "projects", "name")?;
    let called = match keyed {
        Some(key) => renamed(&formers(c, org, shape.kind, key)?, &there.iter().map(|r| (r.i("id"), r.s(key).to_string())).collect()),
        None => renamed(&old_projects, &names.projects.iter().map(|(id, name)| (*id, name.clone())).collect()),
    };
    for name in before.values_mut().filter_map(|w| w.get_mut("project")) {
        if let Some(now) = called.get(name) {
            name.clone_from(now);
        }
    }
    let print_fields: Vec<&str> = table(shape.kind)?.fields.iter().map(|f| f.name).filter(|f| !(shape.kind == "allocations" && *f == "month" && !reader.has("month"))).collect();
    let mut prints: HashMap<String, Vec<usize>> = HashMap::new();
    for (n, r) in there.iter().enumerate() {
        if let Some(key) = keyed {
            prints.entry(r.s(key).to_string()).or_default().push(n);
            continue;
        }
        let mut all = HashSet::from([print(&names, shape, &print_fields, r, None)]);
        let was = before.get(&r.i("id"));
        all.extend(was.map(|w| print(&names, shape, &print_fields, r, Some(w))));
        // A new project may have taken the earlier name of this one since.
        for (_, name) in old_projects.iter().filter(|(id, _)| r.oi("project") == Some(*id)) {
            let mut then = HashMap::from([("project".to_string(), name.clone())]);
            all.insert(print(&names, shape, &print_fields, r, Some(&then)));
            if let Some(w) = was {
                then.extend(w.clone());
                all.insert(print(&names, shape, &print_fields, r, Some(&then)));
            }
        }
        for text in all {
            prints.entry(text).or_default().push(n);
        }
    }

    let mut used = HashSet::new();
    let mut keys = HashSet::new();
    let mut shut: HashMap<String, bool> = HashMap::new();
    let mut lines = vec![];
    for (line, r) in filled {
        let fixes = &a["fixes"][line.to_string()];
        let cells: Cells = reader
            .columns
            .iter()
            .map(|(at, f)| (f.as_str(), fixes[f.as_str()].as_str().unwrap_or_else(|| r.get(*at).map_or("", String::as_str)).trim().to_string()))
            .collect();
        let (mut new, mut errors) = reader.read(&cells);
        let naming = keyed.unwrap_or("project");
        if let Some(now) = called.get(new.s(naming)) {
            new.insert(naming.into(), json!(now));
        }
        let mut out = Line { line, state: "new", values: Row::new(), errors: Map::new(), was: None, month: None, row: Row::new(), id: None };
        if errors.is_empty() {
            if let Some(key) = keyed {
                let value = new.s(key).to_string();
                if !keys.insert(value.clone()) {
                    errors.insert(key.into(), json!("bad_value"));
                } else if let Some(n) = prints.get(&value).and_then(|all| all.first()) {
                    let old = &there[*n];
                    out.id = Some(old.i("id"));
                    let was = before.get(&old.i("id"));
                    new.retain(|f, v| old.get(f) != Some(v) && was.and_then(|w| w.get(f)) != Some(&names.shown(shape.kind, f, v)));
                    out.state = if new.is_empty() { "same" } else { "changed" };
                    out.was = Some(new.keys().map(|f| (f.clone(), old[f].clone())).collect());
                }
            } else {
                let mut full = defaults(shape.kind);
                full.extend(new);
                new = full;
                out.month = rows::counts_in(c, shape.kind, &Row::from_iter(new.clone().into_iter().chain([("org".to_string(), json!(org))])))?;
                let same = prints.get(&print(&names, shape, &print_fields, &new, None)).and_then(|all| all.iter().find(|n| !used.contains(*n)));
                if let Some(n) = same {
                    used.insert(*n);
                    out.state = "same";
                } else if let Some(m) = &out.month {
                    let closed = match shut.get(m) {
                        Some(b) => *b,
                        None => *shut.entry(m.clone()).or_insert(is_closed(c, org, m)?),
                    };
                    if closed {
                        out.state = "closed";
                    }
                }
            }
        }
        if !errors.is_empty() {
            out.state = "unread";
        }
        out.values = if out.state == "changed" || out.state == "same" && keyed.is_some() {
            reader.shown(&cells, &reader.read(&cells).0, &errors)
        } else {
            reader.shown(&cells, &new, &errors)
        };
        (out.row, out.errors) = (new, errors);
        lines.push(out);
    }
    let over = a["over"].as_array().into_iter().flatten().filter_map(|n| n.as_u64().map(|n| n as usize)).collect();
    let newest_first = shape.kind == "bank_txs" && falls(&lines);
    Ok(Checked { kind: shape.kind, lines, over, newest_first })
}

/// Whether the bank wrote the newest transaction first: by the chain of balances, else by the days.
fn falls(lines: &[Line]) -> bool {
    let good: Vec<&Row> = lines.iter().filter(|l| l.state != "unread").map(|l| &l.row).collect();
    let step = |r: &Row| if r.s("dir") == "in" { r.i("amount") } else { -r.i("amount") };
    let (mut up, mut down) = (0, 0);
    for w in good.windows(2) {
        if let (Some(a), Some(b)) = (w[0].oi("balance"), w[1].oi("balance")) {
            up += usize::from(b == a + step(w[1]));
            down += usize::from(a == b + step(w[0]));
        }
    }
    let at = |r: Option<&&Row>| r.map(|r| (r.s("date").to_string(), r.s("time").to_string()));
    if up != down { down > up } else { at(good.first()) > at(good.last()) }
}

impl Checked {
    fn n(&self, state: &str) -> usize {
        self.lines.iter().filter(|l| l.state == state).count()
    }
    pub fn news(&self) -> usize {
        self.n("new")
    }
    /// Lines whose new values the person wants in place of the old.
    pub fn changes(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(|l| l.state == "changed" && self.over.contains(&l.line))
    }
    pub fn months(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for m in self.lines.iter().filter(|l| l.state == "new").filter_map(|l| l.month.clone()) {
            *out.entry(m).or_default() += 1;
        }
        out
    }

    pub fn json(&self) -> Value {
        const ORDER: [&str; 5] = ["unread", "changed", "closed", "new", "same"];
        let mut all: Vec<&Line> = self.lines.iter().collect();
        all.sort_by_key(|l| ORDER.iter().position(|s| *s == l.state));
        let rows: Vec<Value> = all.iter().take(200).map(|l| json!({ "line": l.line, "state": l.state, "values": l.values, "errors": l.errors, "was": l.was })).collect();
        let months: Vec<Value> = self.months().into_iter().rev().map(|(month, n)| json!({ "month": month, "n": n })).collect();
        json!({ "new": self.news(), "same": self.n("same"), "unread": self.n("unread"), "changed": self.n("changed"), "closed": self.n("closed"), "months": months, "rows": rows })
    }
}

pub fn save(mut ch: Change, done: Checked, name: &str) -> Rpc {
    let (added, changed) = (done.news(), done.changes().count());
    if added + changed == 0 {
        return Err(user("error.nothing"));
    }
    let month = done.months().into_iter().max_by_key(|(m, n)| (*n, m.clone())).map_or(ch.month.clone(), |(m, _)| m);
    let file: String = name.trim().chars().take(200).collect();
    let batch = ch.add("batches", row(json!({ "file": file, "kind": done.kind, "rows": added, "at": now_ms() })))?;
    let names = Names::load(ch.c, ch.org)?;
    let mut projects: HashMap<String, i64> = names.projects.iter().map(|(id, name)| (name.clone(), *id)).collect();
    let mut place = |ch: &mut Change, r: &mut Row| -> Out<()> {
        if let Some(name) = r.get("project").and_then(Value::as_str).map(String::from) {
            let id = match projects.get(&name) {
                Some(id) => *id,
                None => *projects.entry(name.clone()).or_insert(save::project(ch, &json!(name), Some(batch))?),
            };
            r.insert("project".into(), json!(id));
        }
        Ok(())
    };
    for l in done.changes() {
        let was = rows::own(ch.c, done.kind, ch.org, l.id.unwrap_or(0))?;
        save::correct(&mut ch, done.kind, &was, l.row.clone(), &file)?;
    }
    let mut new: Vec<&Line> = done.lines.iter().filter(|l| l.state == "new").collect();
    if done.newest_first {
        new.reverse();
    }
    for l in new {
        let mut r = l.row.clone();
        place(&mut ch, &mut r)?;
        r.insert("batch".into(), json!(batch));
        ch.add(done.kind, r)?;
    }
    ch.log(&month, "", "import", json!({ "file": file, "table": done.kind, "n": added + changed }))?;
    ch.done(false)?;
    Ok(json!({ "undo": null, "batch": batch, "added": added, "changed": changed, "month": month }))
}

/// Takes out everything a file brought in.
pub fn undo(mut ch: Change, id: i64) -> Rpc {
    let b = rows::own(ch.c, "batches", ch.org, id)?;
    if b.b("undone") {
        return Err(user("error.gone"));
    }
    if close::of_batch(ch.c, &b)?.1.is_some() {
        return Err(user("error.batch_closed"));
    }
    let kind = table(b.s("kind"))?.name;
    let brought = load(ch.c, kind, "WHERE batch = ?1 ORDER BY id", [id])?;
    for r in &brought {
        save::drop_row(&mut ch, kind, r.i("id"))?;
    }
    if kind != "projects" {
        // Projects that came into being with it, unless something else uses them by now.
        let unused = "WHERE batch = ?1 AND id NOT IN (SELECT project FROM allocations) AND id NOT IN (SELECT project FROM services)";
        for p in load(ch.c, "projects", unused, [id])? {
            match save::drop_row(&mut ch, "projects", p.i("id")) {
                Err(e) if e != user("error.used") => return Err(e),
                _ => {}
            }
        }
    }
    ch.set("batches", &b, row(json!({ "undone": true })))?;
    ch.log(&ch.month, "", "import_undo", json!({ "file": b["file"], "n": brought.len() }))?;
    ch.c.execute("DELETE FROM undos", [])?;
    ch.done(false)?;
    Ok(json!({ "removed": brought.len() }))
}

pub fn link_count(c: &Connection, org: i64, batch: i64) -> Out<(Row, usize)> {
    let b = rows::own(c, "batches", org, batch)?;
    let names = Names::load(c, org)?;
    let kind = table(b.s("kind"))?.name;
    let mut n = 0;
    if link::pairs(kind) {
        for id in db::all(c, &format!("SELECT id FROM {kind} WHERE batch = ?1"), [batch], |r| r.get(0))? {
            n += rows::links_of(c, &names, kind, id)?.len();
        }
    }
    Ok((b, n))
}
