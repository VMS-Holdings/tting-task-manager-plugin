//! Every change, for the screen and the tools alike. A change made on what is no longer there answers `conflict` or `gone` and
//! changes nothing. What was handed in is locked until a revision begins.
use crate::business;
use crate::compare::Eval;
use crate::items::{self, Item};
use crate::store::{self, Filing};
use crate::view::{self, View};
use crate::{dates, mask, parse};
use plugin_kit::rpc::{Fault, NOT_FOUND, Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db};

const DOC: usize = 80;
const AROUND: usize = 120;
const REASON: usize = 1000;
const WHY: usize = 500;
const ROWS: usize = 100;
const HISTORY: usize = 5;

pub const METHODS: &[&str] = &[
    "filing.add", "filing.edit", "filing.delete", "filing.submit", "filing.unsubmit", "filing.revise", "value.put", "value.clear", "value.decide", "value.undecide",
    "value.ack", "text.put", "officer.put", "officer.delete", "record.put", "record.delete", "meeting.put", "meeting.delete", "meeting.waive", "table.set",
    "business.put", "business.delete", "restore", "attachment.put", "check.put", "take",
];

pub struct Ed<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub today: &'a str,
}

/// What stands in the way when something else was saved since the person read it.
pub enum Block {
    Conflict(Value),
    Gone,
}
impl Block {
    fn json(self) -> Value {
        match self {
            Block::Conflict(now) => json!({ "conflict": now }),
            Block::Gone => json!({ "gone": true }),
        }
    }
}

/// `seen` is the number the person read, 0 when they saw nothing there. Without it nothing is compared.
fn block(seen: &Value, now: Option<(i64, Value)>) -> Option<Block> {
    let seen = seen.as_i64()?;
    match now {
        None => (seen != 0).then_some(Block::Gone),
        Some((ver, _)) if ver == seen => None,
        Some((_, now)) => Some(Block::Conflict(now)),
    }
}

/// A line of text, or an error when it is longer than `most`.
fn line(a: &Value, key: &str, most: usize) -> Out<String> {
    let text = s(a, key).split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > most { Err(user("error.text_long")) } else { Ok(text) }
}
fn prose(a: &Value, key: &str, most: usize) -> Out<String> {
    let text = s(a, key);
    if text.chars().count() > most { Err(user("error.text_long")) } else { Ok(text) }
}
pub fn cut(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}
fn day(a: &Value, key: &str) -> Out<String> {
    let d = s(a, key);
    if dates::parse(&d).is_some() { Ok(d) } else { Err(user("error.date")) }
}
fn one_of<'a>(text: &str, all: &[&'a str], error: &str) -> Out<&'a str> {
    all.iter().find(|k| **k == text).copied().ok_or_else(|| user(error))
}
fn yes(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}

impl Ed<'_> {
    pub fn change(&self, method: &str, a: &Value) -> Rpc {
        let id = a["id"].as_i64().unwrap_or_default();
        let before = self.changed(id)?;
        let mut out = match method {
            "filing.add" => self.filing_add(a),
            "filing.edit" => self.filing_edit(id, a),
            "filing.delete" => self.filing_delete(id),
            "filing.submit" => self.submit(id, a),
            "filing.unsubmit" => self.unsubmit(id),
            "filing.revise" => self.revise(id, a),
            "value.put" => self.value_put(id, a),
            "value.clear" => self.value_clear(id, a),
            "value.decide" => self.decide(id, a),
            "value.undecide" => self.undecide(id, &s(a, "item")),
            "value.ack" => self.ack(id, a),
            "text.put" => self.text_put(id, a),
            "officer.put" => self.officer_put(id, &a["row"]),
            "record.put" => self.record_put(id, &a["row"]),
            "meeting.put" => self.meeting_put(id, &a["row"]),
            "meeting.waive" => self.waive(id, a),
            "table.set" => self.table_set(id, a),
            "business.put" => self.business_put(id, &a["row"]),
            "officer.delete" => self.row_delete(id, "officers", a),
            "record.delete" => self.row_delete(id, "records", a),
            "meeting.delete" => self.row_delete(id, "meetings", a),
            "business.delete" => self.business_delete(id, a),
            "restore" => self.restore(id, &a["removed"]),
            "attachment.put" => self.attachment_put(id, a),
            "check.put" => self.check_put(id, a),
            "take" => self.take(id, a),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }?;
        if let Some((row, before)) = before {
            self.taken_back(id, row, before, &a["removed"], &mut out)?;
        }
        db::bump(self.c)?;
        Ok(out)
    }

    /// The open revision with what changed in it.
    fn changed(&self, id: i64) -> Out<Option<(i64, Vec<String>)>> {
        let last = db::one(self.c, "SELECT r.id, r.changed FROM revisions r JOIN filings f ON f.id = r.filing WHERE f.id = ?1 AND f.status = 'revising' ORDER BY r.id DESC LIMIT 1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        Ok(last.map(|(row, changed)| (row, plugin_kit::serde_json::from_str(&changed).unwrap_or_default())))
    }
    fn set_changed(&self, row: i64, changed: &[String]) -> Out<()> {
        self.c.execute("UPDATE revisions SET changed = ?2 WHERE id = ?1", params![row, json!(changed).to_string()])?;
        Ok(())
    }

    /// A removal carries what it marked, and taking it back right away takes the marks back too.
    fn taken_back(&self, id: i64, row: i64, before: Vec<String>, removed: &Value, out: &mut Value) -> Out<()> {
        let rev = db::rev(self.c)?;
        if out["removed"].is_object() {
            let now = self.changed(id)?.map_or(vec![], |c| c.1);
            out["removed"]["marked"] = json!(now.into_iter().filter(|k| !before.contains(k)).collect::<Vec<_>>());
            out["removed"]["rev"] = json!(rev + 1);
        } else if removed.is_object() {
            let marked = removed["marked"].as_array().filter(|_| removed["rev"] == rev);
            let left: Vec<String> = before.into_iter().filter(|k| !marked.is_some_and(|m| m.iter().any(|x| x == k.as_str()))).collect();
            self.set_changed(row, &left)?;
        }
        Ok(())
    }

    /// The filing, when it may be changed.
    pub fn open(&self, id: i64) -> Out<Filing> {
        let f = store::filing(self.c, id)?;
        if f.locked() { Err(user("error.locked")) } else { Ok(f) }
    }

    /// While a revision is open, what changes is written down with it.
    pub fn touch(&self, f: &Filing, key: &str) -> Out<()> {
        let Some((row, mut changed)) = self.changed(f.id)? else { return Ok(()) };
        if !changed.iter().any(|k| k == key) {
            changed.push(key.into());
            self.set_changed(row, &changed)?;
        }
        Ok(())
    }

    // ---------- the filing ----------
    /// A period of at most a year that no other filing of the same kind of data covers.
    fn period(&self, start: &str, end: &str, sample: bool, but: i64) -> Out<()> {
        if dates::parse(start).is_none() || dates::parse(end).is_none() || start > end || dates::plus(&dates::months(start, 12), -1).as_str() < end {
            return Err(user("error.period"));
        }
        let clash = store::filings(self.c)?.iter().any(|f| f.sample == sample && f.id != but && f.start.as_str() <= end && start <= f.end.as_str());
        if clash { Err(user("error.overlap")) } else { Ok(()) }
    }

    pub fn new_filing(&self, kind: &str, nonprofit: bool, start: &str, end: &str, sample: bool) -> Out<Filing> {
        self.period(start, end, sample, 0)?;
        self.c.execute("INSERT INTO filings (kind, nonprofit, start, end, sample) VALUES (?1, ?2, ?3, ?4, ?5)", params![kind, nonprofit, start, end, sample])?;
        store::filing(self.c, self.c.last_insert_rowid())
    }

    fn filing_add(&self, a: &Value) -> Rpc {
        let kind = one_of(&s(a, "kind"), &items::KINDS, "error.kind")?;
        let end = day(a, "end")?;
        let start = if a["start"].is_null() { dates::year_start(&end) } else { day(a, "start")? };
        let f = self.new_filing(kind, a["nonprofit"].as_bool().unwrap_or(true), &start, &end, false)?;
        self.carry_over(&f)?;
        let typed = self.env.texts.t(&self.env.lang, "doc.typed", &[]);
        let (item, side) = if kind == "general_union" { ("members_all", items::ONLY) } else { ("members_total", items::ROSTER) };
        let rows: Vec<Value> = [("members", item, side), ("capital", "capital", items::APPROVED)]
            .into_iter()
            .filter(|(arg, ..)| !a[*arg].is_null())
            .map(|(arg, item, side)| json!({ "item": item, "side": side, "value": a[arg], "doc": typed }))
            .collect();
        if !rows.is_empty() {
            self.value_put(f.id, &json!({ "rows": rows }))?;
        }
        Ok(json!({ "id": f.id }))
    }

    /// What stays the same from year to year. No money, no numbers of people, no meetings and no marks on attachments.
    fn carry_over(&self, f: &Filing) -> Out<()> {
        let Some(last) = store::filings(self.c)?.into_iter().find(|o| !o.sample && o.id != f.id && o.end < f.end) else { return Ok(()) };
        self.c.execute("INSERT INTO texts (filing, key, value, doc, spot) SELECT ?1, key, value, doc, spot FROM texts WHERE filing = ?2 AND key NOT IN ('plan', 'result', 'unmet', 'microloan')", [f.id, last.id])?;
        self.c.execute("INSERT INTO officers (filing, post, name, career, employee) SELECT ?1, post, name, career, employee FROM officers WHERE filing = ?2 ORDER BY id", [f.id, last.id])?;
        self.c.execute("INSERT INTO records (filing, kind, day, body) SELECT ?1, kind, day, body FROM records WHERE filing = ?2 AND kind = 'history' ORDER BY id", [f.id, last.id])?;
        self.c.execute("INSERT INTO tables (filing, type, basis, live) SELECT ?1, type, basis, live FROM tables WHERE filing = ?2", [f.id, last.id])?;
        self.c.execute("INSERT INTO businesses (filing, type, main, name) SELECT ?1, type, main, name FROM businesses WHERE filing = ?2 ORDER BY id", [f.id, last.id])?;
        Ok(())
    }

    fn filing_edit(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        if let Some(b) = block(&a["ver"], Some((f.ver, f.json()))) {
            return Ok(b.json());
        }
        let kind = if a["kind"].is_null() { f.kind.clone() } else { one_of(&s(a, "kind"), &items::KINDS, "error.kind")?.to_string() };
        let start = if a["start"].is_null() { f.start.clone() } else { day(a, "start")? };
        let end = if a["end"].is_null() { f.end.clone() } else { day(a, "end")? };
        self.period(&start, &end, f.sample, id)?;
        let no_board = a["no_board"].as_bool().unwrap_or(f.no_board);
        if no_board && !f.no_board && !View::load(self.c, id, self.today)?.can_no_board() {
            return Err(user("error.no_board"));
        }
        let nonprofit = a["nonprofit"].as_bool().unwrap_or(f.nonprofit);
        self.c.execute(
            "UPDATE filings SET kind = ?2, nonprofit = ?3, start = ?4, end = ?5, no_board = ?6, ver = ver + 1 WHERE id = ?1",
            params![id, kind, nonprofit, start, end, no_board],
        )?;
        self.touch(&f, "filing")?;
        Ok(json!({ "ver": f.ver + 1 }))
    }

    fn filing_delete(&self, id: i64) -> Rpc {
        store::filing(self.c, id)?;
        remove(self.c, id)?;
        Ok(json!({ "n": 1 }))
    }

    fn submit(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let on = day(a, "day")?;
        if on <= f.end || on.as_str() > self.today {
            return Err(user("error.submit_day"));
        }
        let status = if f.status == "revising" { "revised" } else { "submitted" };
        self.status(id, status, Some(&on))
    }

    fn status(&self, id: i64, status: &str, on: Option<&str>) -> Rpc {
        self.c.execute("UPDATE filings SET status = ?2, submitted_on = ?3, ver = ver + 1 WHERE id = ?1", params![id, status, on])?;
        Ok(json!({}))
    }

    /// Takes back a mark pressed by mistake.
    fn unsubmit(&self, id: i64) -> Rpc {
        let f = store::filing(self.c, id)?;
        match f.status.as_str() {
            "submitted" => self.status(id, "draft", None),
            "revised" => self.status(id, "revising", None),
            _ => Err(user("error.status")),
        }
    }

    fn revise(&self, id: i64, a: &Value) -> Rpc {
        let f = store::filing(self.c, id)?;
        if !f.locked() {
            return Err(user("error.status"));
        }
        let reason = prose(a, "reason", REASON)?;
        if reason.is_empty() {
            return Err(user("error.reason"));
        }
        self.c.execute("INSERT INTO revisions (filing, day, reason) VALUES (?1, ?2, ?3)", params![id, self.today, reason])?;
        self.status(id, "revising", None)
    }

    // ---------- values ----------
    fn items(&self, id: i64) -> Out<Vec<Item>> {
        let k = store::kept(self.c, id)?;
        let mut all = view::items_of(&k);
        // A dividend found in the papers of a cooperative that may not pay one is kept, and pointed at.
        if !all.iter().any(|i| i.key == "dividend") {
            all.extend(items::list("general", true).into_iter().filter(|i| i.key == "dividend"));
        }
        Ok(all)
    }

    pub fn value_put(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let rows = a["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
        if rows.is_empty() || rows.len() > ROWS {
            return Err(user("error.nothing"));
        }
        let known = self.items(id)?;
        for r in rows {
            let (item, side) = (s(r, "item"), s(r, "side"));
            let it = known.iter().find(|i| i.key == item).ok_or_else(|| user("error.side"))?;
            let value = r["value"].as_i64().ok_or_else(|| user("error.number"))?;
            items::fits(it, &side, value).map_err(user)?;
            let now = store::cell(self.c, id, &item, &side)?;
            let now = now.map(|c| (c.ver, json!({ "item": item, "side": side, "value": c.value, "ver": c.ver })));
            if let Some(b) = block(&r["ver"], now) {
                return Ok(b.json());
            }
        }
        let mut vers = json!({});
        for r in rows {
            let key = format!("{}/{}", s(r, "item"), s(r, "side"));
            vers[key] = json!(self.cell_put(&f, r)?);
        }
        Ok(json!({ "n": rows.len(), "vers": vers }))
    }

    fn cell_put(&self, f: &Filing, r: &Value) -> Out<i64> {
        let by = s(r, "by");
        let by = if ["ai", "rules", "plugin"].contains(&by.as_str()) { by.as_str() } else { "person" };
        let unit = r["unit"].as_i64().unwrap_or(1).clamp(1, 1_000_000_000);
        let around = cut(&mask::hide(&s(r, "around")), AROUND);
        let (item, side) = (s(r, "item"), s(r, "side"));
        self.c.execute(
            "INSERT INTO cells (filing, item, side, value, unit, doc, spot, around, by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (filing, item, side) DO UPDATE SET value = excluded.value, unit = excluded.unit, doc = excluded.doc, spot = excluded.spot, around = excluded.around, by = excluded.by, ver = ver + 1",
            params![f.id, item, side, r["value"].as_i64(), unit, line(r, "doc", DOC)?, line(r, "spot", DOC)?, around, by],
        )?;
        self.touch(f, &item)?;
        Ok(store::cell(self.c, f.id, &item, &side)?.map_or(1, |c| c.ver))
    }

    fn value_clear(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let (item, side) = (s(a, "item"), s(a, "side"));
        let Some(c) = store::cell(self.c, id, &item, &side)? else { return Ok(Block::Gone.json()) };
        let row = json!({ "item": item, "side": side, "value": c.value, "unit": c.unit, "doc": c.doc, "spot": c.spot, "around": c.around, "by": c.by, "ver": c.ver });
        if let Some(b) = block(&a["ver"], Some((c.ver, row.clone()))) {
            return Ok(b.json());
        }
        self.c.execute("DELETE FROM cells WHERE filing = ?1 AND item = ?2 AND side = ?3", params![id, item, side])?;
        self.touch(&f, &item)?;
        Ok(json!({ "removed": { "table": "cells", "row": row } }))
    }

    fn decide(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let v = View::load(self.c, id, self.today)?;
        let item = s(a, "item");
        let e = v.items.get(&item).ok_or_else(|| user("error.side"))?;
        let reason = prose(a, "reason", WHY)?;
        if reason.is_empty() {
            return Err(user("error.reason"));
        }
        if s(a, "stamp") != e.stamp || e.sides.is_empty() {
            return Ok(json!({ "conflict": true }));
        }
        if !decidable(e) {
            return Err(user("error.status"));
        }
        let side = s(a, "side");
        let value = if side == "other" {
            let value = a["value"].as_i64().ok_or_else(|| user("error.number"))?;
            items::fits(&e.item, e.item.sides[0], value).map_err(user)?;
            value
        } else {
            e.side(&side).ok_or_else(|| user("error.side"))?.value
        };
        self.settle(&f, &item, &side, Some(value), &reason, &e.stamp)
    }

    fn settle(&self, f: &Filing, item: &str, side: &str, value: Option<i64>, reason: &str, stamp: &str) -> Rpc {
        self.c.execute("UPDATE decisions SET live = 0 WHERE filing = ?1 AND item = ?2", params![f.id, item])?;
        self.c.execute(
            "INSERT INTO decisions (filing, item, side, value, reason, stamp, day) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![f.id, item, side, value, reason, stamp, self.today],
        )?;
        self.touch(f, item)?;
        Ok(json!({}))
    }

    fn undecide(&self, id: i64, item: &str) -> Rpc {
        let f = self.open(id)?;
        self.c.execute("UPDATE decisions SET live = 0 WHERE filing = ?1 AND item = ?2", params![id, item])?;
        self.touch(&f, item)?;
        Ok(json!({}))
    }

    fn ack(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let v = View::load(self.c, id, self.today)?;
        let item = s(a, "item");
        let e = v.items.get(&item).filter(|e| e.item.check).ok_or_else(|| user("error.side"))?;
        if s(a, "stamp") != e.stamp {
            return Ok(json!({ "conflict": true }));
        }
        self.settle(&f, &item, "ack", None, "", &e.stamp)
    }

    // ---------- texts ----------
    pub fn text_put(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let key = s(a, "key");
        let most = match key.as_str() {
            "name" | "trade_kind" | "trade_type" | "permit" | "phone" => 100,
            "founded" | "bizno" | "microloan" => 20,
            "address" | "branch1" | "branch2" | "web" | "targets" | "targets_other" | "organs" => 300,
            "purpose" => 2000,
            "plan" | "result" => 5000,
            "unmet" => 3000,
            _ => return Err(user("error.side")),
        };
        let mut value = if most >= 2000 { prose(a, "value", most)? } else { line(a, "value", most)? };
        if !value.is_empty() {
            match key.as_str() {
                "founded" if dates::parse(&value).is_none() => return Err(user("error.date")),
                "microloan" => value = one_of(&value, &["yes", "no"], "error.side")?.into(),
                "bizno" if value != "none" => value = parse::bizno(&value).ok_or_else(|| user("error.bizno"))?,
                "organs" | "targets" => value = words(&key, &value),
                _ => {}
            }
        }
        let now = store::text(self.c, id, &key)?;
        if let Some(b) = block(&a["ver"], now.as_ref().map(|t| (t.ver, t.json()))) {
            return Ok(b.json());
        }
        self.touch(&f, &format!("text.{key}"))?;
        if value.is_empty() {
            self.c.execute("DELETE FROM texts WHERE filing = ?1 AND key = ?2", params![id, key])?;
            return Ok(json!({ "ver": null }));
        }
        let ver = now.map_or(1, |t| t.ver + 1);
        self.c.execute("INSERT OR REPLACE INTO texts (filing, key, value, doc, spot, ver) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, key, value, line(a, "doc", DOC)?, line(a, "spot", DOC)?, ver])?;
        Ok(json!({ "ver": ver }))
    }

    // ---------- rows ----------
    /// Whether the row may be written: None is a new one.
    fn row_block(&self, r: &Value, now: Option<Value>) -> Option<Block> {
        r["id"].as_i64()?;
        let Some(now) = now else { return Some(Block::Gone) };
        block(&r["ver"], Some((now["ver"].as_i64().unwrap_or_default(), now)))
    }

    fn saved(&self, r: &Value, table: &str) -> Rpc {
        let id = r["id"].as_i64().unwrap_or_else(|| self.c.last_insert_rowid());
        let ver = db::count(self.c, &format!("SELECT ver FROM {table} WHERE id = ?1"), [id])?;
        Ok(json!({ "id": id, "ver": ver }))
    }

    pub fn officer_put(&self, id: i64, r: &Value) -> Rpc {
        let f = self.open(id)?;
        let now = r["id"].as_i64().and_then(|n| store::officers(self.c, id).ok()?.into_iter().find(|o| o["id"] == n));
        if let Some(b) = self.row_block(r, now) {
            return Ok(b.json());
        }
        let post = one_of(&s(r, "post"), &["chair", "director", "auditor"], "error.side")?;
        let (name, career) = (line(r, "name", 60)?, line(r, "career", 500)?);
        if name.is_empty() {
            return Err(user("error.name"));
        }
        self.c.execute(
            "INSERT INTO officers (id, filing, post, name, career, employee) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET post = excluded.post, name = excluded.name, career = excluded.career, employee = excluded.employee, ver = ver + 1",
            params![r["id"].as_i64(), id, post, name, career, yes(&r["employee"])],
        )?;
        self.touch(&f, "officer")?;
        self.saved(r, "officers")
    }

    pub fn record_put(&self, id: i64, r: &Value) -> Rpc {
        let f = self.open(id)?;
        let all = store::records(self.c, id)?;
        let now = r["id"].as_i64().and_then(|n| all.iter().find(|o| o["id"] == n).cloned());
        if let Some(b) = self.row_block(r, now) {
            return Ok(b.json());
        }
        let kind = one_of(&s(r, "kind"), &["history", "community", "oversight"], "error.side")?;
        if kind == "history" && r["id"].is_null() && all.iter().filter(|o| o["kind"] == "history").count() >= HISTORY {
            return Err(user("error.history_full"));
        }
        let body = prose(r, "body", if kind == "history" { 200 } else { 1000 })?;
        if body.is_empty() {
            return Err(user("error.body"));
        }
        self.c.execute(
            "INSERT INTO records (id, filing, kind, day, body) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO UPDATE SET day = excluded.day, body = excluded.body, ver = ver + 1",
            params![r["id"].as_i64(), id, kind, day(r, "day")?, body],
        )?;
        self.touch(&f, &format!("record.{kind}"))?;
        self.saved(r, "records")
    }

    pub fn meeting_put(&self, id: i64, r: &Value) -> Rpc {
        let f = self.open(id)?;
        let now = r["id"].as_i64().map(|n| store::meeting(self.c, id, n)).transpose()?.flatten();
        if let Some(b) = self.row_block(r, now.map(|m| m.json())) {
            return Ok(b.json());
        }
        let side = one_of(&s(r, "side"), &["minutes", "activity"], "error.side")?;
        let kind = one_of(&s(r, "kind"), &["general", "delegates", "board", "other"], "error.side")?;
        let on = day(r, "day")?;
        let time = s(r, "time");
        let clock = |t: &str| t.len() == 5 && t.as_bytes()[2] == b':' && t[..2].parse::<u8>().is_ok_and(|h| h < 24) && t[3..].parse::<u8>().is_ok_and(|m| m < 60);
        if !time.is_empty() && !(time.is_ascii() && clock(&time)) {
            return Err(user("error.date"));
        }
        let count = |key: &str| match r[key].as_i64() {
            Some(n) if !(0..=10_000_000).contains(&n) => Err(user("error.number")),
            n => Ok(n),
        };
        let (total, present) = (count("total")?, count("present")?);
        if total.zip(present).is_some_and(|(t, p)| p > t) {
            return Err(user("error.present"));
        }
        let assembly = matches!(kind, "general" | "delegates");
        let mut note = line(r, "note", 200)?;
        if assembly && !matches!(note.as_str(), "" | "regular" | "special") {
            note = String::new();
        }
        let by = s(r, "by");
        let by = if ["ai", "rules"].contains(&by.as_str()) { by } else { "person".into() };
        self.c.execute(
            "INSERT INTO meetings (id, filing, side, kind, day, time, place, total, present, decided, note, plan_ok, closing_ok, doc, spot, by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT (id) DO UPDATE SET side = excluded.side, kind = excluded.kind, day = excluded.day, time = excluded.time, place = excluded.place, total = excluded.total, present = excluded.present,
             decided = excluded.decided, note = excluded.note, plan_ok = excluded.plan_ok, closing_ok = excluded.closing_ok, doc = excluded.doc, spot = excluded.spot, by = excluded.by, ver = ver + 1",
            params![r["id"].as_i64(), id, side, kind, on, time, line(r, "place", 200)?, total, present, prose(r, "decided", 1000)?, note, assembly && yes(&r["plan_ok"]), assembly && yes(&r["closing_ok"]), line(r, "doc", DOC)?, line(r, "spot", DOC)?, by],
        )?;
        self.touch(&f, &format!("meeting.{kind}"))?;
        self.saved(r, "meetings")
    }

    fn waive(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let row = a["row"].as_i64().unwrap_or_default();
        let Some(m) = store::meeting(self.c, id, row)?.filter(|m| m.side == "activity") else { return Ok(Block::Gone.json()) };
        self.c.execute("UPDATE meetings SET waived = ?2, ver = ver + 1 WHERE id = ?1", params![row, prose(a, "reason", WHY)?])?;
        self.touch(&f, &format!("meeting.{}", m.kind))?;
        Ok(json!({}))
    }

    fn row_delete(&self, id: i64, table: &str, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let row = a["row"].as_i64().unwrap_or_default();
        let found = match table {
            "officers" => store::officers(self.c, id)?.into_iter().find(|o| o["id"] == row),
            "records" => store::records(self.c, id)?.into_iter().find(|o| o["id"] == row),
            _ => store::meeting(self.c, id, row)?.map(|m| m.json()),
        };
        let Some(found) = found else { return Ok(Block::Gone.json()) };
        self.c.execute(&format!("DELETE FROM {table} WHERE id = ?1 AND filing = ?2"), [row, id])?;
        let kind = found["kind"].as_str().unwrap_or_default();
        self.touch(&f, &match table { "officers" => "officer".into(), "records" => format!("record.{kind}"), _ => format!("meeting.{kind}") })?;
        Ok(json!({ "removed": { "table": table, "row": found } }))
    }

    // ---------- the main business ----------
    fn table_set(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let kind = one_of(&s(a, "type"), &business::TYPES, "error.side")?;
        let now = store::table(self.c, id, kind)?;
        if let Some(t) = &now && let Some(b) = block(&a["ver"], Some((t.ver, json!({ "type": t.kind, "basis": t.basis, "live": t.live, "ver": t.ver })))) {
            return Ok(b.json());
        }
        let bases = business::bases(kind);
        let was = now.as_ref().map(|t| t.basis.clone());
        let basis = if a["basis"].is_null() { was.clone().unwrap_or_else(|| bases[0].into()) } else { one_of(&s(a, "basis"), bases, "error.side")?.to_string() };
        let live = a["on"].as_bool().unwrap_or_else(|| now.as_ref().is_none_or(|t| t.live));
        if was.is_some_and(|w| w != basis) {
            // 40 people are not 40 hours: the numbers do not move along.
            for b in store::businesses(self.c, id)?.iter().filter(|b| b.kind == kind) {
                self.forget(id, b.id)?;
            }
        }
        self.c.execute(
            "INSERT INTO tables (filing, type, basis, live) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (filing, type) DO UPDATE SET basis = excluded.basis, live = excluded.live, ver = ver + 1",
            params![id, kind, basis, live],
        )?;
        if business::is_fixed(kind) && !store::businesses(self.c, id)?.iter().any(|b| b.kind == kind) {
            for main in [true, false] {
                self.c.execute("INSERT INTO businesses (filing, type, main) VALUES (?1, ?2, ?3)", params![id, kind, main])?;
            }
        }
        self.touch(&f, &format!("biz.{kind}"))?;
        Ok(json!({ "ver": store::table(self.c, id, kind)?.map_or(1, |t| t.ver) }))
    }

    /// Removes the numbers of one business.
    fn forget(&self, id: i64, row: i64) -> Out<()> {
        for table in ["cells", "decisions"] {
            self.c.execute(&format!("DELETE FROM {table} WHERE filing = ?1 AND item IN (?2, ?3)"), params![id, format!("biz.{row}.plan"), format!("biz.{row}.done")])?;
        }
        Ok(())
    }

    pub fn business_put(&self, id: i64, r: &Value) -> Rpc {
        let f = self.open(id)?;
        let all = store::businesses(self.c, id)?;
        let now = r["id"].as_i64().and_then(|n| all.iter().find(|b| b.id == n));
        if let Some(b) = self.row_block(r, now.map(|b| json!({ "id": b.id, "type": b.kind, "main": b.main, "name": b.name, "ver": b.ver }))) {
            return Ok(b.json());
        }
        let kind = match now {
            Some(b) => b.kind.clone(),
            None => one_of(&s(r, "type"), &business::TYPES, "error.side")?.to_string(),
        };
        if business::is_fixed(&kind) || all.len() >= 200 {
            return Err(user("error.status"));
        }
        if store::table(self.c, id, &kind)?.is_none() {
            self.table_set(id, &json!({ "type": kind }))?;
        }
        let main = r["main"].as_bool().or(now.map(|b| b.main)).ok_or_else(|| user("error.undecided"))?;
        self.c.execute(
            "INSERT INTO businesses (id, filing, type, main, name) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO UPDATE SET main = excluded.main, name = excluded.name, ver = ver + 1",
            params![r["id"].as_i64(), id, kind, main, line(r, "name", 100)?],
        )?;
        self.touch(&f, &format!("biz.{kind}"))?;
        self.saved(r, "businesses")
    }

    fn business_delete(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let row = a["row"].as_i64().unwrap_or_default();
        let Some(b) = store::businesses(self.c, id)?.into_iter().find(|b| b.id == row) else { return Ok(Block::Gone.json()) };
        if business::is_fixed(&b.kind) {
            return Err(user("error.status"));
        }
        let (mut cells, mut decisions) = (vec![], vec![]);
        for part in ["plan", "done"] {
            let item = format!("biz.{row}.{part}");
            decisions.extend(db::all(self.c, "SELECT side, value, reason, stamp, day, live FROM decisions WHERE filing = ?1 AND item = ?2 ORDER BY id", params![id, item], |r| {
                Ok(json!({ "part": part, "side": r.get::<_, String>(0)?, "value": r.get::<_, Option<i64>>(1)?, "reason": r.get::<_, String>(2)?, "stamp": r.get::<_, String>(3)?, "day": r.get::<_, String>(4)?, "live": r.get::<_, bool>(5)? }))
            })?);
            for side in [items::APPROVED, items::BOOK, items::RESULT] {
                if let Some(c) = store::cell(self.c, id, &item, side)? {
                    cells.push(json!({ "item": item, "side": side, "value": c.value, "unit": c.unit, "doc": c.doc, "spot": c.spot, "around": c.around, "by": c.by }));
                }
            }
        }
        self.forget(id, row)?;
        self.c.execute("DELETE FROM businesses WHERE id = ?1", [row])?;
        self.touch(&f, &format!("biz.{}", b.kind))?;
        Ok(json!({ "removed": { "table": "businesses", "row": { "id": b.id, "type": b.kind, "main": b.main, "name": b.name }, "cells": cells, "decisions": decisions } }))
    }

    /// Puts back what a removal gave.
    fn restore(&self, id: i64, removed: &Value) -> Rpc {
        self.open(id)?;
        let r = &removed["row"];
        let mut new = r.clone();
        if let Some(o) = new.as_object_mut() {
            o.remove("id");
            o.remove("ver");
        }
        match removed["table"].as_str().unwrap_or_default() {
            "cells" => {
                if store::cell(self.c, id, &s(r, "item"), &s(r, "side"))?.is_none() {
                    self.value_put(id, &json!({ "rows": [new] }))?;
                }
            }
            "officers" => drop(self.officer_put(id, &new)?),
            "records" => drop(self.record_put(id, &new)?),
            "meetings" => {
                let saved = self.meeting_put(id, &new)?;
                self.c.execute("UPDATE meetings SET waived = ?2 WHERE id = ?1", params![saved["id"].as_i64(), cut(&s(r, "waived"), WHY)])?;
            }
            "businesses" => {
                // Its values and decisions are kept under its id, so it gets the same one.
                let row = r["id"].as_i64().unwrap_or_default();
                if db::count(self.c, "SELECT count(*) FROM businesses WHERE id = ?1", [row])? > 0 {
                    return Ok(json!({}));
                }
                let saved = self.business_put(id, &new)?["id"].as_i64();
                self.c.execute("UPDATE businesses SET id = ?2 WHERE id = ?1", params![saved, row])?;
                for cell in removed["cells"].as_array().into_iter().flatten() {
                    self.value_put(id, &json!({ "rows": [cell] }))?;
                }
                for d in removed["decisions"].as_array().into_iter().flatten() {
                    let part = one_of(&s(d, "part"), &["plan", "done"], "error.side")?;
                    self.c.execute(
                        "INSERT INTO decisions (filing, item, side, value, reason, stamp, day, live) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![id, format!("biz.{row}.{part}"), s(d, "side"), d["value"].as_i64(), cut(&s(d, "reason"), WHY), s(d, "stamp"), s(d, "day"), yes(&d["live"])],
                    )?;
                }
            }
            _ => return Err(user("error.gone")),
        }
        Ok(json!({}))
    }

    // ---------- attachments and marks ----------
    fn attachment_put(&self, id: i64, a: &Value) -> Rpc {
        let f = self.open(id)?;
        let key = s(a, "key");
        if !["bylaws", "closing_report", "statements", "minutes_plan", "minutes_closing", "minutes_board", "evidence", "microloan_report"].contains(&key.as_str()) {
            return Err(user("error.side"));
        }
        let now = store::paper(self.c, id, &key)?;
        let shown = |p: &store::Paper| json!({ "key": key, "on": p.on, "file": p.file, "cleaned": p.cleaned, "note": p.note, "ver": p.ver });
        if let Some(b) = block(&a["ver"], now.as_ref().map(|p| (p.ver, shown(p)))) {
            return Ok(b.json());
        }
        let was = now.unwrap_or_default();
        let file = if a["file"].is_null() { was.file } else { line(a, "file", 120)? };
        let note = if a["note"].is_null() { was.note } else { line(a, "note", 200)? };
        self.c.execute(
            "INSERT INTO attachments (filing, key, ready, file, cleaned, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (filing, key) DO UPDATE SET ready = excluded.ready, file = excluded.file, cleaned = excluded.cleaned, note = excluded.note, ver = ver + 1",
            params![id, key, a["ready"].as_bool().unwrap_or(was.on), file, a["cleaned"].as_bool().unwrap_or(was.cleaned), note],
        )?;
        self.touch(&f, &format!("attach.{key}"))?;
        Ok(json!({ "ver": was.ver + 1 }))
    }

    fn check_put(&self, id: i64, a: &Value) -> Rpc {
        self.open(id)?;
        let key = s(a, "key");
        if !["founded", "purpose", "nonop", "form", "sealed", "must_edu", "must_coop", "must_pr", "community", "entrusted"].contains(&key.as_str()) {
            return Err(user("error.side"));
        }
        let sql = if yes(&a["on"]) { "INSERT OR IGNORE INTO checks (filing, key) VALUES (?1, ?2)" } else { "DELETE FROM checks WHERE filing = ?1 AND key = ?2" };
        self.c.execute(sql, params![id, key])?;
        Ok(json!({}))
    }
}

/// Whether there is a difference here for the person to settle. What only follows from another item is settled there.
pub fn decidable(e: &Eval) -> bool {
    e.undecided() || e.status == "decided"
}

/// Only the words the screen knows, in its order.
pub fn words(key: &str, value: &str) -> String {
    const ORGANS: &[&str] = &["general", "delegates", "board"];
    const TARGETS: &[&str] = &["low_income", "senior", "disabled", "youth", "defector", "single_parent", "long_jobless", "homeless", "breadwinner", "foreign_worker", "bullied", "career_break", "marriage_migrant", "minor", "other"];
    let given: Vec<&str> = value.split(',').map(str::trim).collect();
    let known = if key == "organs" { ORGANS } else { TARGETS };
    known.iter().filter(|w| given.contains(w)).copied().collect::<Vec<_>>().join(",")
}

/// Everything of a filing.
pub fn remove(c: &Connection, id: i64) -> Out<()> {
    for table in ["cells", "decisions", "texts", "officers", "records", "meetings", "tables", "businesses", "attachments", "checks", "revisions", "offers"] {
        c.execute(&format!("DELETE FROM {table} WHERE filing = ?1"), [id])?;
    }
    c.execute("DELETE FROM filings WHERE id = ?1", [id])?;
    Ok(())
}
