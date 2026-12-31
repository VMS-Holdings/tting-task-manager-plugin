//! The one table to check before anything is saved. What was read is kept as it was written and judged again each time it is
//! looked at, so it always fits what is kept by then.
use crate::book::{Book, Kind, Leave, Stage, Staff};
use crate::day::{self, DAY};
use crate::form::{self, Bad, bad, number};
use crate::issue::Counts;
use crate::record::{self, Rec, Records};
use crate::rpc::{Out, Rpc, user};
use crate::{db, leave, reader, staff, words};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const FIELDS: [&str; 14] = ["kind", "staff", "day", "came", "went", "next", "rest", "note", "leave_kind", "label", "from", "to", "reason", "on"];

pub struct Draft {
    /// `table` or `model`.
    pub by: String,
    pub base: String,
    pub sample: bool,
    /// The text the rows are from. None is kept for a file.
    pub text: String,
    /// Left out because their quotes are not in the text.
    pub dropped: i64,
    /// An answer was as long as it may be: something may be missing.
    pub full: bool,
    pub rows: Vec<Value>,
}

pub fn load(c: &Connection) -> Out<Option<Draft>> {
    let found: Option<(String, bool)> = db::one(c, "SELECT body, sample FROM draft WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let Some((body, sample)) = found else { return Ok(None) };
    let v: Value = serde_json::from_str(&body).unwrap_or_default();
    Ok(Some(Draft::from(&v, sample)))
}

impl Draft {
    fn from(v: &Value, sample: bool) -> Self {
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Draft { by: text("by"), base: text("base"), sample, text: text("text"), dropped: v["dropped"].as_i64().unwrap_or(0), full: v["full"] == true, rows: v["rows"].as_array().cloned().unwrap_or_default() }
    }

    fn body(&self) -> Value {
        json!({ "by": self.by, "base": self.base, "text": self.text, "dropped": self.dropped, "full": self.full, "rows": self.rows })
    }

    pub fn keep(&self, c: &Connection) -> Out<()> {
        c.execute("INSERT INTO draft (id, body, sample) VALUES (1, ?1, ?2) ON CONFLICT (id) DO UPDATE SET body = excluded.body, sample = excluded.sample", (self.body().to_string(), self.sample))?;
        Ok(())
    }

    /// Adds rows under new ids and puts together what is about one person and day.
    pub fn add(&mut self, b: &Book, rows: Vec<Value>) {
        let last = self.rows.iter().filter_map(|r| r["id"].as_i64()).max().unwrap_or(0);
        for (n, mut r) in rows.into_iter().enumerate() {
            r["id"] = json!(last + 1 + n as i64);
            self.rows.push(r);
        }
        self.merge(b);
    }

    /// Of one person and day the earliest coming and the latest going. A row that cannot be read, was corrected or was
    /// turned on or off by hand stays by itself.
    fn merge(&mut self, b: &Book) {
        let mut at: HashMap<(String, String), usize> = HashMap::new();
        let mut out: Vec<Value> = vec![];
        for r in std::mem::take(&mut self.rows) {
            let (g, wrong) = record::read_fields(&r);
            let who = text(&r, "who");
            let person = r["staff"].as_i64().or_else(|| words::person(&b.staff, who).map(|s| s.id));
            let person = person.map_or_else(|| words::key(words::bare(who)), |id| format!("#{id}"));
            if r["kind"] != "record" || r["by_hand"] == true || r["on"].is_boolean() || !wrong.is_empty() || form::date(&r["day"]).is_none() || person.is_empty() {
                out.push(r);
                continue;
            }
            let i = *at.entry((person, text(&r, "day").to_string())).or_insert(out.len());
            let Some(first) = out.get_mut(i) else {
                out.push(r);
                continue;
            };
            let old = record::read_fields(first).0;
            let late = |g: &record::Given| g.went.map(|w| if g.came.is_some_and(|came| w < came) { w + DAY } else { w });
            let came = old.came.into_iter().chain(g.came).min();
            let went = late(&old).into_iter().chain(late(&g)).max();
            first["came"] = json!(came.map(day::write_time));
            first["went"] = json!(went.map(day::write_time));
            first["next"] = json!(went.filter(|w| *w >= DAY).map(|_| true));
            if first["rest"].is_null() {
                first["rest"] = r["rest"].clone();
            }
            for (k, by, most) in [("note", ", ", record::NOTE), ("quote", "\n", 1000)] {
                let (a, b) = (text(first, k).to_string(), text(&r, k));
                if !b.is_empty() && !a.contains(b) {
                    first[k] = json!(form::clip(&if a.is_empty() { b.to_string() } else { format!("{a}{by}{b}") }, most));
                }
            }
        }
        self.rows = out;
    }

    fn find(&mut self, id: &Value) -> Out<&mut Value> {
        self.rows.iter_mut().find(|r| r["id"] == *id).ok_or(user("error.gone"))
    }
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default().trim()
}

// ---------- judging ----------

enum Act {
    Record { was: Option<Rec>, after: Rec },
    Leave(Leave),
}

struct Judged {
    row: Value,
    /// What the row would do, when it is on.
    act: Option<Act>,
}

/// Judges the rows in order. Each sees what the ones before it that are on would do. People to be added have ids under 0.
struct Judge<'a> {
    c: &'a Connection,
    b: Book,
    now: NaiveDateTime,
    sample: bool,
    records: HashMap<(i64, NaiveDate), Rec>,
}

impl Judge<'_> {
    fn person(&mut self, r: &Value) -> Option<i64> {
        if let Some(id) = r["staff"].as_i64().filter(|id| self.b.person(*id).is_some()) {
            return Some(id);
        }
        let who = text(r, "who");
        if let Some(s) = words::person(&self.b.staff, who) {
            return Some(s.id);
        }
        let joined = form::date(&r["joined"]).filter(|_| !who.is_empty())?;
        let id = -1 - self.b.staff.iter().filter(|s| s.id < 0).count() as i64;
        self.b.staff.push(Staff { sample: self.sample, ..Staff::new(id, &form::clip(words::bare(who), 40), joined) });
        Some(id)
    }

    fn row(&mut self, r: &Value) -> Out<Judged> {
        let person = self.person(r);
        let mut row = json!({ "staff": person.filter(|id| *id > 0), "by_hand": r["by_hand"] == true, "days": null, "before": null, "after": null });
        for k in ["id", "kind", "who", "joined", "quote"] {
            row[k] = r[k].clone();
        }
        let mut wrong = Bad::new();
        if person.is_none() {
            wrong.extend(bad("staff", if text(r, "who").is_empty() { "bad.staff_empty" } else { "bad.person" }));
        }
        let (state, act) = if r["kind"] == "leave" { self.leave(r, person, &mut row, &mut wrong) } else { self.record(r, person, &mut row, &mut wrong)? };
        let state = if wrong.is_empty() { state } else { "fix" };
        let on = match state {
            "fix" | "same" => false,
            _ => r["on"].as_bool().unwrap_or(state != "change"),
        };
        row["state"] = json!(state);
        row["on"] = json!(on);
        row["problems"] = Value::Object(wrong);
        let act = act.filter(|_| on);
        match &act {
            Some(Act::Record { after, .. }) => drop(self.records.insert((after.staff, after.day), after.clone())),
            Some(Act::Leave(l)) => self.b.leaves.push(Leave { id: -r["id"].as_i64().unwrap_or(1), ..l.clone() }),
            None => {}
        }
        Ok(Judged { row, act })
    }

    fn record(&self, r: &Value, person: Option<i64>, row: &mut Value, wrong: &mut Bad) -> Out<(&'static str, Option<Act>)> {
        let (g, unread) = record::read_fields(r);
        wrong.extend(unread);
        let on = record::read_day(&r["day"], self.now).map_err(|b| wrong.extend(b)).ok();
        row["day"] = r["day"].clone();
        row["came"] = g.came.map_or(r["came"].clone(), |t| json!(day::write_time(t)));
        row["went"] = g.went.map_or(r["went"].clone(), |t| json!(day::write_time(t)));
        row["next"] = json!(g.went.is_some_and(|t| t >= DAY));
        row["rest"] = g.rest.map_or(r["rest"].clone(), |n| json!(n));
        row["note"] = json!(g.note);
        row["was"] = Value::Null;
        let Some((staff, on)) = person.zip(on) else { return Ok(("fix", None)) };
        let was = match self.records.get(&(staff, on)) {
            Some(r) => Some(r.clone()),
            None => record::get(self.c, staff, on)?,
        };
        row["was"] = was.as_ref().map_or(Value::Null, Rec::json);
        if !wrong.is_empty() {
            return Ok(("fix", None));
        }
        match record::over(was.as_ref(), staff, on, &g) {
            Err(b) => {
                wrong.extend(b);
                Ok(("fix", None))
            }
            Ok((state, after)) => {
                if g.went.is_some() {
                    row["next"] = json!(after.went.is_some_and(|w| w >= DAY));
                }
                row["after"] = after.times();
                let after = Rec { sample: was.as_ref().map_or(self.sample, |w| w.sample), ..after };
                Ok((state, Some(Act::Record { was, after })))
            }
        }
    }

    fn leave(&self, r: &Value, person: Option<i64>, row: &mut Value, wrong: &mut Bad) -> (&'static str, Option<Act>) {
        for k in ["leave_kind", "label", "from", "to", "reason"] {
            row[k] = r[k].clone();
        }
        let asked = json!({ "staff": person, "kind": r["leave_kind"], "label": r["label"], "from": r["from"], "to": r["to"], "reason": r["reason"] });
        let l = match leave::read(&self.b, &asked) {
            Ok(l) => l,
            Err(b) => {
                wrong.extend(b.into_iter().filter(|(k, _)| k != "staff"));
                return ("fix", None);
            }
        };
        row["to"] = json!(day::write(l.last));
        let same = |x: &&Leave| x.staff == l.staff && x.kind == l.kind && x.label == l.label && x.first == l.first && x.last == l.last && x.stage.holds();
        if let Some(x) = self.b.leaves.iter().find(same) {
            row["days"] = number(self.b.cost(x).0);
            return ("same", None);
        }
        match leave::check(&self.b, &l, self.now) {
            Err(b) => {
                wrong.extend(b);
                ("fix", None)
            }
            Ok(x) => {
                row["days"] = number(x.days);
                row["before"] = number(x.before);
                row["after"] = number(x.after);
                ("leave", Some(Act::Leave(Leave { sample: self.sample, ..l })))
            }
        }
    }
}

/// The rows with what they would do, and everyone known by then.
fn judge(c: &Connection, d: &Draft, b: &Book, now: NaiveDateTime) -> Out<(Vec<Judged>, Vec<Staff>)> {
    let mut j = Judge { c, b: b.clone(), now, sample: d.sample, records: HashMap::new() };
    let rows = d.rows.iter().map(|r| j.row(r)).collect::<Out<Vec<Judged>>>()?;
    Ok((rows, j.b.staff.into_iter().filter(|s| s.id < 0).collect()))
}

/// Changes when what putting the rows in would do changes: the person looked at something else then.
fn stamp(rows: &[Judged]) -> String {
    let told = ["id", "kind", "who", "staff", "state", "day", "was", "after", "note", "leave_kind", "label", "from", "to", "days"];
    let on: Vec<Vec<&Value>> = rows.iter().filter(|j| j.act.is_some()).map(|j| told.iter().filter(|k| **k != "after" || j.row["kind"] == "record").map(|k| &j.row[*k]).collect()).collect();
    let mut h = DefaultHasher::new();
    json!(on).to_string().hash(&mut h);
    format!("{:x}", h.finish())
}

pub fn json(c: &Connection, b: &Book, now: NaiveDateTime) -> Rpc {
    let Some(d) = load(c)? else { return Ok(Value::Null) };
    let judged = judge(c, &d, b, now)?.0;
    let stamp = stamp(&judged);
    let rows: Vec<Value> = judged.into_iter().map(|j| j.row).collect();
    Ok(json!({ "stamp": stamp, "by": d.by, "base": d.base, "sample": d.sample, "dropped": d.dropped, "full": d.full, "rows": rows }))
}

// ---------- correcting ----------

fn there(c: &Connection) -> Out<Draft> {
    load(c)?.ok_or(user("error.gone"))
}

/// Times are kept as `HH:MM`, and the next day apart, however they were typed.
fn tidy_times(r: &mut Value) {
    for k in ["came", "went"] {
        if let Some(t) = r[k].as_str().and_then(words::time).filter(|t| k == "went" || *t < DAY) {
            r[k] = json!(day::write_time(t));
            if t >= DAY {
                r["next"] = json!(true);
            }
        }
    }
}

pub fn set(c: &Connection, v: &Value) -> Rpc {
    let mut d = there(c)?;
    let r = d.find(&v["id"])?;
    let was = r["kind"].clone();
    for (k, x) in v["set"].as_object().into_iter().flatten().filter(|(k, _)| FIELDS.contains(&k.as_str())) {
        r[k] = x.clone();
        if k != "on" {
            r["by_hand"] = json!(true);
        }
    }
    // A new time without a word on the day: which day it is, is worked out again.
    if v["set"].get("next").is_none() && r["next"] == false && ["came", "went"].iter().any(|k| v["set"].get(*k).is_some()) {
        r["next"] = Value::Null;
    }
    for k in ["note", "reason"] {
        if let Some(s) = r[k].as_str().map(|s| form::clip(s, record::NOTE)) {
            r[k] = json!(s);
        }
    }
    // The other kind starts from the day there is.
    if was != r["kind"] && r["kind"] == "leave" {
        let on = r["day"].clone();
        for k in ["from", "to"].into_iter().filter(|k| v["set"][*k].is_null()) {
            r[k] = on.clone();
        }
        if r["leave_kind"].is_null() {
            r["leave_kind"] = json!("annual");
        }
    } else if was != r["kind"] && v["set"]["day"].is_null() {
        r["day"] = r["from"].clone();
    }
    if v["set"].get("went").is_some_and(|w| w.is_null() || w == "") {
        r["next"] = Value::Null;
    }
    tidy_times(r);
    d.keep(c)?;
    Ok(json!({ "ok": true }))
}

/// Tells who a name is: someone there, or a new person with a first day. It goes for every row with the name that has
/// no person yet.
pub fn link(c: &Connection, v: &Value) -> Rpc {
    let mut d = there(c)?;
    let b = Book::load(c)?;
    let staff = v["staff"].as_i64();
    if staff.is_some_and(|id| b.person(id).is_none()) {
        return Err(user("error.gone"));
    }
    if staff.is_none() && form::date(&v["joined"]).is_none() {
        return Ok(json!({ "bad": bad("joined", "bad.day") }));
    }
    let of = |who: &str| words::key(words::bare(who));
    let who = of(v["who"].as_str().unwrap_or_default());
    for r in d.rows.iter_mut().filter(|r| r["staff"].is_null() && of(text(r, "who")) == who) {
        r["staff"] = json!(staff);
        r["joined"] = if staff.is_some() { Value::Null } else { v["joined"].clone() };
    }
    d.merge(&b);
    d.keep(c)?;
    Ok(json!({ "ok": true }))
}

pub fn drop_rows(c: &Connection, v: &Value) -> Rpc {
    let mut d = there(c)?;
    let ids = v["ids"].as_array().cloned().unwrap_or_default();
    d.rows.retain(|r| !ids.contains(&r["id"]));
    if d.rows.is_empty() {
        c.execute("DELETE FROM draft", [])?;
    } else {
        d.keep(c)?;
    }
    Ok(json!({ "ok": true }))
}

/// Also ends the reading: an answer that comes later finds nothing to go to.
pub fn clear(c: &Connection) -> Rpc {
    c.execute("DELETE FROM draft", [])?;
    reader::forget(c)?;
    Ok(json!({ "ok": true }))
}

// ---------- applying and taking back ----------

const UNDO: &str = "undo";

fn counts(c: &Connection, b: &Book, now: NaiveDateTime) -> Out<Counts> {
    Ok(Counts::of(b, &Records::all(c)?, now))
}

/// `stamp`: of the table as the person saw it. When something else would go in by now, nothing does.
pub fn apply(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let d = load(c)?.ok_or(user("error.nothing"))?;
    let b = Book::load(c)?;
    let (rows, new) = judge(c, &d, &b, now)?;
    if v["stamp"].is_string() && v["stamp"] != json!(stamp(&rows)) {
        return Err(user("error.draft_changed"));
    }
    let acts: Vec<Act> = rows.into_iter().filter_map(|j| j.act).collect();
    if acts.is_empty() {
        return Err(user("error.nothing"));
    }
    let before = counts(c, &b, now)?;
    let mut ids: HashMap<i64, i64> = HashMap::new();
    let mut real = |id: i64| -> Out<i64> {
        let Some(s) = new.iter().find(|s| s.id == id) else { return Ok(id) };
        if let Some(id) = ids.get(&id) {
            return Ok(*id);
        }
        ids.insert(id, staff::put(c, s)?);
        Ok(ids[&id])
    };
    let n = acts.len();
    let (mut records, mut leaves): (Vec<(Value, Rec)>, Vec<i64>) = (vec![], vec![]);
    for act in acts {
        match act {
            Act::Record { was, after } => {
                let after = Rec { staff: real(after.staff)?, ..after };
                record::put(c, &after)?;
                match records.iter_mut().find(|(_, r)| (r.staff, r.day) == (after.staff, after.day)) {
                    Some(x) => x.1 = after,
                    None => records.push((was.map_or(Value::Null, |w| w.raw()), after)),
                }
            }
            Act::Leave(l) => leaves.push(leave::put(c, &Leave { id: 0, staff: real(l.staff)?, ..l })?),
        }
    }
    let b = Book::load(c)?;
    let undo = json!({
        "sample": d.sample, "draft": d.body(), "input": db::setting(c, reader::INPUT)?, "job": reader::kept(c)?,
        "records": records.iter().map(|(was, r)| json!({ "was": was, "is": r.raw() })).collect::<Vec<_>>(),
        "leaves": b.leaves.iter().filter(|l| leaves.contains(&l.id)).map(|l| b.leave_json(l)).collect::<Vec<_>>(), "staff": b.staff.iter().filter(|s| ids.values().any(|id| *id == s.id)).map(Staff::raw).collect::<Vec<_>>(),
    });
    db::put_setting(c, UNDO, &undo)?;
    c.execute("DELETE FROM draft", [])?;
    // What is still to be read stays, and so does a text the rows are not from.
    if undo["job"].is_null() && reader::same_text(undo["input"]["text"].as_str().unwrap_or_default(), &d.text) {
        db::put_setting(c, reader::INPUT, &Value::Null)?;
    }
    Ok(json!({ "n": n, "changed": before.changed(&counts(c, &b, now)?) }))
}

pub fn can_undo(c: &Connection) -> Out<bool> {
    Ok(!db::setting(c, UNDO)?.is_null())
}

pub fn forget_undo(c: &Connection, only_sample: bool) -> Out<()> {
    if !only_sample || db::setting(c, UNDO)?["sample"] == true {
        db::put_setting(c, UNDO, &Value::Null)?;
    }
    Ok(())
}

/// Takes back what is still as it was applied. What was changed since stays.
pub fn undo(c: &Connection) -> Rpc {
    let u = db::setting(c, UNDO)?;
    if u.is_null() {
        return Err(user("error.no_undo"));
    }
    let list = |k: &str| u[k].as_array().cloned().unwrap_or_default();
    let (mut undone, mut kept) = (0, 0);
    for x in list("records") {
        let Some(is) = Rec::from_raw(&x["is"]) else { continue };
        if record::get(c, is.staff, is.day)?.as_ref() != Some(&is) {
            kept += 1;
            continue;
        }
        match Rec::from_raw(&x["was"]) {
            Some(was) => record::put(c, &was)?,
            None => record::delete(c, is.staff, is.day)?,
        }
        undone += 1;
    }
    let b = Book::load(c)?;
    for x in list("leaves") {
        let id = x["id"].as_i64().unwrap_or(0);
        // Its cost may have changed with the days off: only what was asked for counts.
        let asked = |v: &Value| ["staff", "kind", "label", "from", "to", "reason"].map(|k| v[k].clone());
        if b.leaves.iter().any(|l| l.id == id && l.stage == Stage::Pending && asked(&b.leave_json(l)) == asked(&x)) {
            c.execute("DELETE FROM leaves WHERE id = ?1", [id])?;
            undone += 1;
        } else {
            kept += 1;
        }
    }
    for x in list("staff") {
        let Some(s) = x["id"].as_i64().and_then(|id| b.person(id)) else { continue };
        if s.raw() != x {
            kept += 1;
        } else if staff::holds(c, s.id)? == (0, 0, 0) {
            c.execute("DELETE FROM staff WHERE id = ?1", [s.id])?;
        }
    }
    // A text read since then is not put aside for the old one.
    let job = reader::kept(c)?;
    if load(c)?.is_none() && (job.is_null() || ["pieces", "done"].iter().all(|k| job[k] == u["job"][k])) {
        Draft::from(&u["draft"], u["sample"] == true).keep(c)?;
        reader::put_back(c, &u["job"])?;
        let empty = db::setting(c, reader::INPUT)?["text"].as_str().is_none_or(|t| t.trim().is_empty());
        if empty {
            db::put_setting(c, reader::INPUT, &u["input"])?;
        }
    }
    db::put_setting(c, UNDO, &Value::Null)?;
    Ok(json!({ "undone": undone, "kept": kept }))
}

/// A row for a leave found in a text. A kind that is not one of the four is another leave of that name.
pub fn leave_kind(said: &str, names: &[(Kind, String)]) -> (Kind, String) {
    let plain = words::key(said);
    let known = Kind::read(&plain).or_else(|| names.iter().find(|(_, n)| words::key(n) == plain).map(|x| x.0));
    match known {
        Some(k) => (k, String::new()),
        None => (Kind::Other, form::clip(&form::line(said), 40)),
    }
}
