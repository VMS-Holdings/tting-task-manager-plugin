//! Notes, calls, meetings, messages, tasks and the lines the plugin writes itself: reading them.
use super::rows::{self, by_ids, lite_of};
use super::stages::stages;
use super::{files, ids_of, int, list_of, tasks};
use crate::cx::{self, Cx, midnight, moment};
use chrono::Duration;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::{self, Connection};
use plugin_kit::serde_json::{self, Value, json};
use std::collections::HashMap;

/// How many open deals an activity is offered to at first.
const DEALS: usize = 5;
const MOST: usize = 1_000;

/// A condition on `activities a`: not in the trash, and not only on records that are.
pub const VISIBLE: &str = "a.deleted_at IS NULL AND (NOT EXISTS (SELECT 1 FROM activity_links v WHERE v.activity = a.id)
    OR EXISTS (SELECT 1 FROM activity_links v JOIN records w ON w.id = v.record WHERE v.activity = a.id AND w.deleted_at IS NULL))";

/// What counting and ordering need of an activity.
#[derive(Debug, Clone)]
pub struct Line {
    pub id: i64,
    pub kind: String,
    pub at: i64,
    pub outcome: Option<String>,
    pub done_at: Option<i64>,
    pub due: Option<String>,
    pub due_time: Option<String>,
}

impl Line {
    pub const COLUMNS: &str = "a.id, a.type, a.at, a.outcome, a.done_at, a.due, a.due_time";

    pub fn read(r: &rusqlite::Row, from: usize) -> rusqlite::Result<Self> {
        Ok(Line {
            id: r.get(from)?,
            kind: r.get(from + 1)?,
            at: r.get(from + 2)?,
            outcome: r.get(from + 3)?,
            done_at: r.get(from + 4)?,
            due: r.get(from + 5)?,
            due_time: r.get(from + 6)?,
        })
    }

    /// A meeting that does not take place.
    pub fn is_off(&self) -> bool {
        matches!(self.outcome.as_deref(), Some("canceled" | "no_show")) && self.kind == "meeting"
    }

    pub fn due_at(&self) -> Option<i64> {
        let day = cx::day(self.due.as_deref()?)?;
        Some(self.due_time.as_deref().and_then(cx::time).map_or_else(|| midnight(day), |t| moment(day, t)))
    }

    /// Where it stands in the stream.
    fn when(&self) -> i64 {
        if self.kind == "task" { self.done_at.or_else(|| self.due_at()).unwrap_or(self.at) } else { self.at }
    }
}

/// When it happened, if it has and it counts as an activity.
pub fn counts_as_past(line: &Line, now: i64) -> Option<i64> {
    let at = match line.kind.as_str() {
        "auto" => None,
        "task" => line.done_at,
        _ => Some(line.at).filter(|_| !line.is_off()),
    };
    at.filter(|at| *at <= now)
}

/// The latest first, the pinned one before all.
pub fn of_record(_cx: &Cx, c: &Connection, id: i64) -> Out<Vec<Line>> {
    let sql = format!(
        "SELECT {}, l.pinned FROM activity_links l JOIN activities a ON a.id = l.activity WHERE l.record = ?1 AND a.deleted_at IS NULL",
        Line::COLUMNS
    );
    let mut lines = db::all(c, &sql, [id], |r| Ok((r.get::<_, bool>(7)?, Line::read(r, 0)?)))?;
    lines.sort_by_cached_key(|(pinned, l)| std::cmp::Reverse((*pinned, l.when(), l.id)));
    Ok(lines.into_iter().map(|l| l.1).collect())
}

pub fn activities(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let id = super::id_of(a, "id")?;
    if by_ids(cx, c, &[id])?.is_empty() {
        return rows::missing(c, id);
    }
    let types: Vec<&str> = a["types"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let from = a["from"].as_str().and_then(cx::day).map_or(i64::MIN, midnight);
    let to = a["to"].as_str().and_then(cx::day).map_or(i64::MAX, |d| midnight(d + Duration::days(1)));
    let fits = |l: &Line| (types.is_empty() || types.contains(&l.kind.as_str())) && (from..to).contains(&l.when());
    let ids: Vec<i64> = of_record(cx, c, id)?.iter().filter(|l| fits(l)).map(|l| l.id).collect();
    let limit = int(&a["limit"]).map_or(MOST, |n| n.clamp(0, MOST as i64) as usize);
    let (total, rows) = page(cx, c, ids, &s(a, "q"), limit, Some(id))?;
    Ok(json!({ "total": total, "rows": rows }))
}

/// The first `limit` of those that hold every word of `q`.
pub fn page(cx: &Cx, c: &Connection, ids: Vec<i64>, q: &str, limit: usize, on: Option<i64>) -> Out<(usize, Vec<Value>)> {
    let words: Vec<String> = q.to_lowercase().split_whitespace().map(String::from).collect();
    if words.is_empty() {
        return Ok((ids.len(), acts(cx, c, &ids[..ids.len().min(limit)], on)?));
    }
    let mut found = acts(cx, c, &ids, on)?;
    found.retain(|act| {
        let text = searchable(act);
        words.iter().all(|w| text.contains(w))
    });
    let total = found.len();
    found.truncate(limit);
    Ok((total, found))
}

fn searchable(act: &Value) -> String {
    let names = ["people", "links"].iter().flat_map(|k| act[k].as_array().into_iter().flatten()).map(|l| &l["name"]);
    let comments = act["comments"].as_array().into_iter().flatten().map(|m| &m["body"]);
    let own = ["title", "body", "subtype"].iter().map(|k| &act[k]);
    own.chain(names).chain(comments).filter_map(Value::as_str).collect::<Vec<_>>().join("\n").to_lowercase()
}

/// `Act` for each id that exists, in the order given. `on`: the record whose pin is shown.
pub fn acts(cx: &Cx, c: &Connection, ids: &[i64], on: Option<i64>) -> Out<Vec<Value>> {
    let list = list_of(ids);
    let mut parts = Parts::read(cx, c, &list, on)?;
    let sql = "SELECT id, type, body, at, end_at, outcome, direction, subtype, channel, owner, title, task_type, priority, due, due_time, remind, repeat_every, repeat_unit, done_at, sample, ev, created_at
        FROM activities WHERE id IN (SELECT value FROM json_each(?1))";
    let mut found: HashMap<i64, Value> = db::all(c, sql, [&list], |r| {
        let text = |i: usize| r.get::<_, Option<String>>(i);
        let (id, due, due_time, done_at) = (r.get::<_, i64>(0)?, text(13)?, text(14)?, r.get::<_, Option<i64>>(18)?);
        let late = done_at.is_none() && due.as_deref().is_some_and(|d| tasks::is_late(d, due_time.as_deref(), cx.now));
        let repeat = r.get::<_, Option<i64>>(16)?.map(|every| Ok::<_, rusqlite::Error>(json!({ "every": every, "unit": text(17)? }))).transpose()?;
        let ev = text(20)?.and_then(|e| serde_json::from_str::<Value>(&e).ok());
        let mut act = json!({
            "id": id, "type": text(1)?, "body": text(2)?, "at": r.get::<_, i64>(3)?, "end_at": r.get::<_, Option<i64>>(4)?, "outcome": text(5)?,
            "direction": text(6)?, "subtype": text(7)?, "channel": text(8)?, "owner": text(9)?, "title": text(10)?, "task_type": text(11)?, "priority": text(12)?,
            "due": due, "due_time": due_time, "remind": r.get::<_, Option<i64>>(15)?, "repeat": repeat, "done_at": done_at, "late": late,
            "sample": r.get::<_, bool>(19)?, "ev": ev, "created_at": r.get::<_, i64>(21)?,
        });
        parts.add_to(id, &mut act);
        Ok((id, act))
    })?
    .into_iter()
    .collect();
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

/// What hangs on activities, by the id of the activity.
struct Parts {
    links: HashMap<i64, Vec<Value>>,
    people: HashMap<i64, Vec<Value>>,
    pinned: HashMap<i64, bool>,
    comments: HashMap<i64, Vec<Value>>,
    files: HashMap<i64, Vec<Value>>,
}

impl Parts {
    fn read(cx: &Cx, c: &Connection, list: &str, on: Option<i64>) -> Out<Self> {
        let sql = "SELECT activity, record, person, pinned FROM activity_links WHERE activity IN (SELECT value FROM json_each(?1)) ORDER BY activity, record";
        let ties = db::all(c, sql, [list], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, bool>(2)?, r.get::<_, bool>(3)?)))?;
        let mut records: Vec<i64> = ties.iter().map(|t| t.1).collect();
        records.sort_unstable();
        records.dedup();
        let stages = stages(c)?;
        let names: HashMap<i64, Value> =
            by_ids(cx, c, &records)?.iter().filter(|r| r.deleted_at.is_none()).map(|r| (r.id, lite_of(cx, c, r, &stages))).collect();
        let mut out = Parts {
            links: HashMap::new(),
            people: HashMap::new(),
            pinned: HashMap::new(),
            comments: comments(c, list)?,
            files: files::of_activities(c, list)?,
        };
        for (act, record, person, pinned) in ties {
            if on == Some(record) {
                out.pinned.insert(act, pinned);
            }
            let Some(name) = names.get(&record) else { continue };
            out.links.entry(act).or_default().push(name.clone());
            if person {
                out.people.entry(act).or_default().push(name.clone());
            }
        }
        Ok(out)
    }

    fn add_to(&mut self, id: i64, act: &mut Value) {
        for (key, from) in [("links", &mut self.links), ("people", &mut self.people), ("comments", &mut self.comments), ("files", &mut self.files)] {
            act[key] = json!(from.remove(&id).unwrap_or_default());
        }
        act["pinned"] = json!(self.pinned.get(&id) == Some(&true));
    }
}

fn comments(c: &Connection, list: &str) -> Out<HashMap<i64, Vec<Value>>> {
    let sql = "SELECT activity, id, body, at, edited_at FROM comments WHERE activity IN (SELECT value FROM json_each(?1)) ORDER BY at, id";
    let rows = db::all(c, sql, [list], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            json!({ "id": r.get::<_, i64>(1)?, "body": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "edited_at": r.get::<_, Option<i64>>(4)? }),
        ))
    })?;
    let mut out: HashMap<i64, Vec<Value>> = HashMap::new();
    rows.into_iter().for_each(|(id, m)| out.entry(id).or_default().push(m));
    Ok(out)
}

/// The records an activity is offered to at first: the ones given, the primary company, and open deals of a contact or a company.
pub fn first_links(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let mut ids: Vec<i64> = vec![];
    for r in by_ids(cx, c, &ids_of(&a["ids"]))?.iter().filter(|r| r.deleted_at.is_none()) {
        ids.push(r.id);
        ids.extend(r.company.iter().filter(|_| r.kind != "company").map(|n| n.id));
        if r.kind != "deal" {
            ids.extend(open_deals(c, r.id)?.into_iter().take(DEALS));
        }
    }
    Ok(json!({ "links": super::lite(cx, c, &ids_of(&json!(ids)))? }))
}

/// The deals linked to a record that are neither won nor lost, the newest first.
pub fn open_deals(c: &Connection, record: i64) -> Out<Vec<i64>> {
    let sql = "SELECT r.id FROM links l JOIN records r ON r.id = l.other JOIN stages s ON s.id = r.stage
        WHERE l.record = ?1 AND r.kind = 'deal' AND r.deleted_at IS NULL AND s.kind = 'open' ORDER BY r.created_at DESC, r.id DESC";
    Ok(db::all(c, sql, [record], |r| r.get(0))?)
}
