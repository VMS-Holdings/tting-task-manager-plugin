//! Reads what is kept. Changes are in `edit`.
use crate::compare::{Cell, Cells, Decision};
use crate::dates;
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, Row, Result as Sql, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default)]
pub struct Filing {
    pub id: i64,
    pub kind: String,
    pub nonprofit: bool,
    pub start: String,
    pub end: String,
    pub status: String,
    pub submitted_on: String,
    pub no_board: bool,
    pub sample: bool,
    pub ver: i64,
}

impl Filing {
    fn of(r: &Row<'_>) -> Sql<Self> {
        Ok(Filing {
            id: r.get(0)?, kind: r.get(1)?, nonprofit: r.get(2)?, start: r.get(3)?, end: r.get(4)?, status: r.get(5)?,
            submitted_on: r.get::<_, Option<String>>(6)?.unwrap_or_default(), no_board: r.get(7)?, sample: r.get(8)?, ver: r.get(9)?,
        })
    }
    pub fn locked(&self) -> bool {
        matches!(self.status.as_str(), "submitted" | "revised")
    }
    /// A fiscal year is named after the year it begins in.
    pub fn year(&self) -> i64 {
        dates::parse(&self.start).map_or(0, |d| d.0)
    }
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "kind": self.kind, "nonprofit": self.nonprofit, "start": self.start, "end": self.end, "year": self.year(),
            "status": self.status, "submitted_on": self.submitted_on, "no_board": self.no_board, "sample": self.sample, "ver": self.ver, "locked": self.locked() })
    }
}

const FILING: &str = "SELECT id, kind, nonprofit, start, end, status, submitted_on, no_board, sample, ver FROM filings";

/// The newest first.
pub fn filings(c: &Connection) -> Out<Vec<Filing>> {
    Ok(db::all(c, &format!("{FILING} ORDER BY end DESC, id DESC"), [], Filing::of)?)
}
pub fn filing(c: &Connection, id: i64) -> Out<Filing> {
    db::one(c, &format!("{FILING} WHERE id = ?1"), [id], Filing::of)?.ok_or_else(|| user("error.gone"))
}

#[derive(Debug, Clone, Default)]
pub struct Text {
    pub value: String,
    pub doc: String,
    pub spot: String,
    pub ver: i64,
}
impl Text {
    pub fn json(&self) -> Value {
        json!({ "value": self.value, "doc": self.doc, "spot": self.spot, "ver": self.ver })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Meeting {
    pub id: i64,
    pub side: String,
    pub kind: String,
    pub day: String,
    pub time: String,
    pub place: String,
    pub total: Option<i64>,
    pub present: Option<i64>,
    pub decided: String,
    pub note: String,
    pub plan_ok: bool,
    pub closing_ok: bool,
    pub waived: String,
    pub doc: String,
    pub spot: String,
    pub by: String,
    pub ver: i64,
}
impl Meeting {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "side": self.side, "kind": self.kind, "day": self.day, "time": self.time, "place": self.place, "total": self.total,
            "present": self.present, "decided": self.decided, "note": self.note, "plan_ok": self.plan_ok, "closing_ok": self.closing_ok,
            "waived": self.waived, "doc": self.doc, "spot": self.spot, "by": self.by, "ver": self.ver })
    }
    pub fn assembly(&self) -> bool {
        matches!(self.kind.as_str(), "general" | "delegates")
    }
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub kind: String,
    pub basis: String,
    pub live: bool,
    pub ver: i64,
}
#[derive(Debug, Clone)]
pub struct Business {
    pub id: i64,
    pub kind: String,
    pub main: bool,
    pub name: String,
    pub ver: i64,
}
#[derive(Debug, Clone, Default)]
pub struct Paper {
    pub on: bool,
    pub file: String,
    pub cleaned: bool,
    pub note: String,
    pub ver: i64,
}

/// Everything of one filing.
#[derive(Debug, Default)]
pub struct Kept {
    pub filing: Filing,
    pub cells: Cells,
    pub decisions: BTreeMap<String, Vec<Decision>>,
    pub texts: BTreeMap<String, Text>,
    pub officers: Vec<Value>,
    pub records: Vec<Value>,
    pub meetings: Vec<Meeting>,
    pub tables: Vec<Tab>,
    pub businesses: Vec<Business>,
    pub papers: BTreeMap<String, Paper>,
    pub checks: BTreeSet<String>,
    pub revisions: Vec<(String, String, Vec<String>)>,
    pub offers: Vec<Value>,
}

pub fn cell_of(r: &Row<'_>, at: usize) -> Sql<Cell> {
    Ok(Cell { value: r.get(at)?, unit: r.get(at + 1)?, doc: r.get(at + 2)?, spot: r.get(at + 3)?, around: r.get(at + 4)?, by: r.get(at + 5)?, ver: r.get(at + 6)? })
}
pub const CELL: &str = "value, unit, doc, spot, around, by, ver";

pub fn cell(c: &Connection, id: i64, item: &str, side: &str) -> Out<Option<Cell>> {
    Ok(db::one(c, &format!("SELECT {CELL} FROM cells WHERE filing = ?1 AND item = ?2 AND side = ?3"), params![id, item, side], |r| cell_of(r, 0))?)
}
pub fn text(c: &Connection, id: i64, key: &str) -> Out<Option<Text>> {
    Ok(db::one(c, "SELECT value, doc, spot, ver FROM texts WHERE filing = ?1 AND key = ?2", params![id, key], |r| {
        Ok(Text { value: r.get(0)?, doc: r.get(1)?, spot: r.get(2)?, ver: r.get(3)? })
    })?)
}
fn meeting_of(r: &Row<'_>) -> Sql<Meeting> {
    Ok(Meeting {
        id: r.get(0)?, side: r.get(1)?, kind: r.get(2)?, day: r.get(3)?, time: r.get(4)?, place: r.get(5)?, total: r.get(6)?, present: r.get(7)?,
        decided: r.get(8)?, note: r.get(9)?, plan_ok: r.get(10)?, closing_ok: r.get(11)?, waived: r.get(12)?, doc: r.get(13)?, spot: r.get(14)?, by: r.get(15)?, ver: r.get(16)?,
    })
}
const MEETING: &str = "SELECT id, side, kind, day, time, place, total, present, decided, note, plan_ok, closing_ok, waived, doc, spot, by, ver FROM meetings";
pub fn meetings(c: &Connection, id: i64) -> Out<Vec<Meeting>> {
    Ok(db::all(c, &format!("{MEETING} WHERE filing = ?1 ORDER BY day, time, id"), [id], meeting_of)?)
}
pub fn meeting(c: &Connection, id: i64, row: i64) -> Out<Option<Meeting>> {
    Ok(db::one(c, &format!("{MEETING} WHERE filing = ?1 AND id = ?2"), [id, row], meeting_of)?)
}
pub fn officers(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, post, name, career, employee, ver FROM officers WHERE filing = ?1 ORDER BY CASE post WHEN 'chair' THEN 0 WHEN 'director' THEN 1 ELSE 2 END, id", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "post": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "career": r.get::<_, String>(3)?, "employee": r.get::<_, bool>(4)?, "ver": r.get::<_, i64>(5)? }))
    })?)
}
pub fn records(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, kind, day, body, ver FROM records WHERE filing = ?1 ORDER BY day, id", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "day": r.get::<_, String>(2)?, "body": r.get::<_, String>(3)?, "ver": r.get::<_, i64>(4)? }))
    })?)
}
pub fn table(c: &Connection, id: i64, kind: &str) -> Out<Option<Tab>> {
    Ok(tables(c, id)?.into_iter().find(|t| t.kind == kind))
}
pub fn tables(c: &Connection, id: i64) -> Out<Vec<Tab>> {
    let mut all = db::all(c, "SELECT type, basis, live, ver FROM tables WHERE filing = ?1", [id], |r| Ok(Tab { kind: r.get(0)?, basis: r.get(1)?, live: r.get(2)?, ver: r.get(3)? }))?;
    all.sort_by_key(|t| crate::business::TYPES.iter().position(|k| *k == t.kind));
    Ok(all)
}
pub fn businesses(c: &Connection, id: i64) -> Out<Vec<Business>> {
    Ok(db::all(c, "SELECT id, type, main, name, ver FROM businesses WHERE filing = ?1 ORDER BY main DESC, id", [id], |r| {
        Ok(Business { id: r.get(0)?, kind: r.get(1)?, main: r.get(2)?, name: r.get(3)?, ver: r.get(4)? })
    })?)
}
pub fn paper(c: &Connection, id: i64, key: &str) -> Out<Option<Paper>> {
    Ok(papers(c, id)?.remove(key))
}
fn papers(c: &Connection, id: i64) -> Out<BTreeMap<String, Paper>> {
    Ok(db::all(c, "SELECT key, ready, file, cleaned, note, ver FROM attachments WHERE filing = ?1", [id], |r| {
        Ok((r.get(0)?, Paper { on: r.get(1)?, file: r.get(2)?, cleaned: r.get(3)?, note: r.get(4)?, ver: r.get(5)? }))
    })?.into_iter().collect())
}
pub fn offers(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT item, plugin, value, more, day FROM offers WHERE filing = ?1 ORDER BY item", [id], |r| {
        Ok(json!({ "item": r.get::<_, String>(0)?, "plugin": r.get::<_, String>(1)?, "value": r.get::<_, i64>(2)?, "more": r.get::<_, i64>(3)?, "day": r.get::<_, String>(4)? }))
    })?)
}

pub fn kept(c: &Connection, id: i64) -> Out<Kept> {
    let mut k = Kept { filing: filing(c, id)?, ..Kept::default() };
    for (item, side, cell) in db::all(c, &format!("SELECT item, side, {CELL} FROM cells WHERE filing = ?1"), [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, cell_of(r, 2)?)))? {
        k.cells.entry(item).or_default().insert(side, cell);
    }
    for (item, d) in db::all(c, "SELECT item, side, value, reason, stamp, day, live FROM decisions WHERE filing = ?1 ORDER BY id", [id], |r| {
        Ok((r.get::<_, String>(0)?, Decision { side: r.get(1)?, value: r.get(2)?, reason: r.get(3)?, stamp: r.get(4)?, day: r.get(5)?, live: r.get(6)? }))
    })? {
        k.decisions.entry(item).or_default().push(d);
    }
    k.texts = db::all(c, "SELECT key, value, doc, spot, ver FROM texts WHERE filing = ?1", [id], |r| Ok((r.get(0)?, Text { value: r.get(1)?, doc: r.get(2)?, spot: r.get(3)?, ver: r.get(4)? })))?.into_iter().collect();
    k.officers = officers(c, id)?;
    k.records = records(c, id)?;
    k.meetings = meetings(c, id)?;
    k.tables = tables(c, id)?;
    k.businesses = businesses(c, id)?;
    k.papers = papers(c, id)?;
    k.checks = db::all(c, "SELECT key FROM checks WHERE filing = ?1", [id], |r| r.get(0))?.into_iter().collect();
    k.revisions = db::all(c, "SELECT day, reason, changed FROM revisions WHERE filing = ?1 ORDER BY id", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?
        .into_iter()
        .map(|(day, reason, changed)| (day, reason, plugin_kit::serde_json::from_str(&changed).unwrap_or_default()))
        .collect();
    k.offers = offers(c, id)?;
    Ok(k)
}
