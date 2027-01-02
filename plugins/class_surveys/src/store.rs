//! The rows, and one change of them. Every write goes through `Change`, which remembers each row as it was, so that one
//! button can take the whole change back.
use crate::dates::{self, Day};
use crate::db;
use crate::rpc::{Out, user};
use crate::text::Texts;
use crate::view::Book;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, Row, params_from_iter};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};

const UNDO_KEPT: i64 = 100;

#[derive(Clone, Debug)]
pub struct Vessel {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub name: String,
    pub imo: Option<String>,
    pub kind: String,
    pub class: Option<String>,
    pub flag: Option<String>,
    pub built: Option<Day>,
    pub gt: Option<i64>,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct Fleet {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub name: String,
    pub vessels: Vec<i64>,
}

#[derive(Clone, Debug)]
pub struct Cert {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub vessel: Option<i64>,
    pub kind: String,
    pub custom: Option<String>,
    pub form: String,
    pub number: String,
    pub issuer: String,
    pub issued: Option<Day>,
    pub expires: Option<Day>,
    pub cycle: Option<Day>,
    pub cycle_manual: bool,
    pub extended: Option<Day>,
    pub note: String,
    pub newer: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    /// The day it was written down.
    pub since: Option<Day>,
    pub vessel: Option<i64>,
    pub cert: Option<i64>,
    pub kind: String,
    pub nth: Option<i64>,
    pub name: Option<String>,
    pub opens: Option<Day>,
    pub base: Option<Day>,
    pub due: Option<Day>,
    pub gap: Option<(Day, Day)>,
    pub manual: bool,
    pub recheck: bool,
    pub repeat: Option<i64>,
    pub last_on: Option<Day>,
    pub handled: String,
    pub done_on: Option<Day>,
}

#[derive(Clone, Debug)]
pub struct Booking {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub vessel: Option<i64>,
    pub status: String,
    pub office: String,
    pub port: String,
    pub arrive: Option<Day>,
    pub depart: Option<Day>,
    pub attend: Option<Day>,
    pub attend_end: Option<Day>,
    pub time: Option<String>,
    pub mail_to: String,
    pub note: String,
    pub subject: String,
    pub body: String,
    pub letter_lang: String,
    pub letter_edited: bool,
    pub prep: Value,
}

#[derive(Clone, Debug)]
pub struct Port {
    pub id: i64,
    pub rev: i64,
    pub sample: bool,
    pub vessel: i64,
    pub port: String,
    pub arrive: Day,
    pub depart: Day,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct File {
    pub id: i64,
    pub cert: i64,
    pub name: String,
    pub path: String,
    pub size: i64,
}

/// One table of rows with an id.
pub trait Rec: Sized {
    const TABLE: &'static str;
    fn read(r: &Row<'_>) -> rusqlite::Result<Self>;
    fn rev(&self) -> i64 {
        0
    }
}

fn day(r: &Row<'_>, col: &str) -> rusqlite::Result<Option<Day>> {
    Ok(r.get::<_, Option<String>>(col)?
        .and_then(|s| dates::read(&s)))
}

fn sure_day(r: &Row<'_>, col: &str) -> rusqlite::Result<Day> {
    day(r, col)?.ok_or(rusqlite::Error::InvalidColumnName(col.into()))
}

impl Rec for Vessel {
    const TABLE: &'static str = "vessels";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Vessel {
            id: r.get("id")?,
            rev: r.get("rev")?,
            sample: r.get("sample")?,
            name: r.get("name")?,
            imo: r.get("imo")?,
            kind: r.get("kind")?,
            class: r.get("class")?,
            flag: r.get("flag")?,
            built: day(r, "built")?,
            gt: r.get("gt")?,
            note: r.get("note")?,
        })
    }
    fn rev(&self) -> i64 {
        self.rev
    }
}

impl Rec for Fleet {
    const TABLE: &'static str = "fleets";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Fleet {
            id: r.get("id")?,
            rev: r.get("rev")?,
            sample: r.get("sample")?,
            name: r.get("name")?,
            vessels: serde_json::from_str(&r.get::<_, String>("vessels")?).unwrap_or_default(),
        })
    }
    fn rev(&self) -> i64 {
        self.rev
    }
}

impl Rec for Cert {
    const TABLE: &'static str = "certs";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Cert {
            id: r.get("id")?,
            rev: r.get("rev")?,
            sample: r.get("sample")?,
            vessel: r.get("vessel_id")?,
            kind: r.get("kind")?,
            custom: r.get("custom")?,
            form: r.get("form")?,
            number: r.get("number")?,
            issuer: r.get("issuer")?,
            issued: day(r, "issued")?,
            expires: day(r, "expires")?,
            cycle: day(r, "cycle")?,
            cycle_manual: r.get("cycle_manual")?,
            extended: day(r, "extended")?,
            note: r.get("note")?,
            newer: r.get("newer_id")?,
        })
    }
    fn rev(&self) -> i64 {
        self.rev
    }
}

impl Rec for Item {
    const TABLE: &'static str = "items";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        let since: String = r.get("created_at")?;
        Ok(Item {
            id: r.get("id")?,
            rev: r.get("rev")?,
            sample: r.get("sample")?,
            since: since.get(..10).and_then(dates::read),
            vessel: r.get("vessel_id")?,
            cert: r.get("cert_id")?,
            kind: r.get("kind")?,
            nth: r.get("nth")?,
            name: r.get("name")?,
            opens: day(r, "opens")?,
            base: day(r, "base")?,
            due: day(r, "due")?,
            gap: day(r, "gap_from")?.zip(day(r, "gap_to")?),
            manual: r.get("manual")?,
            recheck: r.get("recheck")?,
            repeat: r.get("repeat_months")?,
            last_on: day(r, "last_on")?,
            handled: r.get("handled")?,
            done_on: day(r, "done_on")?,
        })
    }
    fn rev(&self) -> i64 {
        self.rev
    }
}

impl Item {
    /// Still to be done, or done with the new certificate missing: the old end counts until it is there.
    pub fn is_left(&self) -> bool {
        matches!(&*self.handled, "open" | "waiting")
    }

    /// The intermediate survey, which stands in for the annual one of the same year.
    pub fn is_mid(&self) -> bool {
        self.kind == "intermediate" || (self.kind == "periodical" && self.nth.is_none())
    }

    pub fn key(&self) -> String {
        item_key(&self.kind, self.nth)
    }
}

pub fn item_key(kind: &str, nth: Option<i64>) -> String {
    nth.map_or_else(|| kind.to_string(), |n| format!("{kind}:{n}"))
}

impl Rec for Booking {
    const TABLE: &'static str = "bookings";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Booking {
            id: r.get("id")?,
            rev: r.get("rev")?,
            sample: r.get("sample")?,
            vessel: r.get("vessel_id")?,
            status: r.get("status")?,
            office: r.get("office")?,
            port: r.get("port")?,
            arrive: day(r, "arrive")?,
            depart: day(r, "depart")?,
            attend: day(r, "attend")?,
            attend_end: day(r, "attend_end")?,
            time: r.get("time")?,
            mail_to: r.get("mail_to")?,
            note: r.get("note")?,
            subject: r.get("subject")?,
            body: r.get("body")?,
            letter_lang: r.get("letter_lang")?,
            letter_edited: r.get("letter_edited")?,
            prep: serde_json::from_str(&r.get::<_, String>("prep")?).unwrap_or_else(|_| json!([])),
        })
    }
    fn rev(&self) -> i64 {
        self.rev
    }
}

impl Booking {
    pub fn is_open(&self) -> bool {
        matches!(&*self.status, "requested" | "ongoing")
    }
}

impl Rec for Port {
    const TABLE: &'static str = "ports";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Port {
            id: r.get("id")?,
            rev: r.get("rev")?,
            sample: r.get("sample")?,
            vessel: r.get("vessel_id")?,
            port: r.get("port")?,
            arrive: sure_day(r, "arrive")?,
            depart: sure_day(r, "depart")?,
            note: r.get("note")?,
        })
    }
    fn rev(&self) -> i64 {
        self.rev
    }
}

impl Rec for File {
    const TABLE: &'static str = "cert_files";
    fn read(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(File {
            id: r.get("id")?,
            cert: r.get("cert_id")?,
            name: r.get("name")?,
            path: r.get("path")?,
            size: r.get("size")?,
        })
    }
}

/// `rest` is what follows `FROM table`.
pub fn rows<T: Rec>(c: &Connection, rest: &str, p: impl rusqlite::Params) -> Out<Vec<T>> {
    Ok(db::all(
        c,
        &format!("SELECT * FROM {} {rest}", T::TABLE),
        p,
        T::read,
    )?)
}

pub fn get<T: Rec>(c: &Connection, id: i64) -> Out<Option<T>> {
    Ok(rows(c, "WHERE id = ?1", [id])?.pop())
}

pub fn json_day(day: Option<Day>) -> Value {
    day.map_or(Value::Null, |d| json!(dates::write(d)))
}

fn to_sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0)), Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// One row as it is in the file.
fn image(c: &Connection, table: &str, id: i64) -> Out<Option<Map<String, Value>>> {
    let mut st = c.prepare_cached(&format!("SELECT * FROM {table} WHERE id = ?1"))?;
    let cols: Vec<String> = st.column_names().map(String::from).collect();
    let mut found = st.query([id])?;
    let Some(r) = found.next()? else {
        return Ok(None);
    };
    let mut out = Map::new();
    for (i, col) in cols.into_iter().enumerate() {
        let v = match r.get_ref(i)? {
            ValueRef::Integer(n) => json!(n),
            ValueRef::Real(n) => json!(n),
            ValueRef::Text(s) => json!(String::from_utf8_lossy(s)),
            ValueRef::Null | ValueRef::Blob(_) => Value::Null,
        };
        out.insert(col, v);
    }
    Ok(Some(out))
}

type Seen = (&'static str, i64, Option<Map<String, Value>>);

/// One change in one transaction.
pub struct Change<'a> {
    pub c: &'a Connection,
    pub today: Day,
    /// Local time, for `created_at` and `updated_at`.
    pub now: String,
    pub texts: &'a Texts,
    pub lang: &'a str,
    /// New rows are marked as made up.
    pub sample: Cell<bool>,
    seen: RefCell<Vec<Seen>>,
}

impl<'a> Change<'a> {
    pub fn new(
        c: &'a Connection,
        now: chrono::NaiveDateTime,
        texts: &'a Texts,
        lang: &'a str,
    ) -> Self {
        Change {
            c,
            today: now.date(),
            now: now.format("%Y-%m-%dT%H:%M:%S").to_string(),
            texts,
            lang,
            sample: Cell::new(false),
            seen: RefCell::default(),
        }
    }

    pub fn book(&self) -> Out<Book<'a>> {
        Book::read(self.c, self.today, self.texts, self.lang)
    }

    fn see(
        &self,
        table: &'static str,
        id: i64,
        before: impl FnOnce() -> Out<Option<Map<String, Value>>>,
    ) -> Out<()> {
        if !self.seen.borrow().iter().any(|s| s.0 == table && s.1 == id) {
            let before = before()?;
            self.seen.borrow_mut().push((table, id, before));
        }
        Ok(())
    }

    pub fn insert(&self, table: &'static str, cols: &[(&str, Value)]) -> Out<i64> {
        let mut all: Vec<(&str, Value)> = cols.to_vec();
        if !matches!(table, "booking_items" | "notices") {
            all.push(("created_at", json!(self.now)));
        }
        if !matches!(table, "booking_items" | "notices" | "cert_files") {
            all.push(("updated_at", json!(self.now)));
            if !all.iter().any(|(k, _)| *k == "sample") {
                all.push(("sample", json!(self.sample.get())));
            }
        }
        let names: Vec<&str> = all.iter().map(|(k, _)| *k).collect();
        let marks = vec!["?"; all.len()].join(", ");
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({marks})",
            names.join(", ")
        );
        self.c
            .prepare_cached(&sql)?
            .execute(params_from_iter(all.iter().map(|(_, v)| to_sql(v))))?;
        let id = self.c.last_insert_rowid();
        self.see(table, id, || Ok(None))?;
        Ok(id)
    }

    /// Writes only when something is different.
    pub fn update(&self, table: &'static str, id: i64, cols: &[(&str, Value)]) -> Out<()> {
        let Some(was) = image(self.c, table, id)? else {
            return Err(user("error.gone"));
        };
        let same = |k: &str, v: &Value| to_sql(&was[k]) == to_sql(v);
        if cols.iter().all(|(k, v)| same(k, v)) {
            return Ok(());
        }
        self.see(table, id, || Ok(Some(was.clone())))?;
        let mut sets: Vec<String> = cols.iter().map(|(k, _)| format!("{k} = ?")).collect();
        let mut values: Vec<Sql> = cols.iter().map(|(_, v)| to_sql(v)).collect();
        if was.contains_key("rev") {
            sets.push("rev = rev + 1, updated_at = ?".into());
            values.push(Sql::Text(self.now.clone()));
        }
        values.push(Sql::Integer(id));
        let sql = format!("UPDATE {table} SET {} WHERE id = ?", sets.join(", "));
        self.c
            .prepare_cached(&sql)?
            .execute(params_from_iter(values))?;
        Ok(())
    }

    pub fn delete(&self, table: &'static str, id: i64) -> Out<()> {
        self.see(table, id, || image(self.c, table, id))?;
        self.c
            .prepare_cached(&format!("DELETE FROM {table} WHERE id = ?1"))?
            .execute([id])?;
        Ok(())
    }

    /// Keeps what is needed to take the change back. None when nothing changed.
    pub fn keep(self) -> Out<Option<i64>> {
        let mut kept = vec![];
        for (table, id, before) in self.seen.into_inner() {
            let after = image(self.c, table, id)?;
            if before != after {
                kept.push(json!({ "table": table, "id": id, "before": before, "after": after }));
            }
        }
        if kept.is_empty() {
            return Ok(None);
        }
        self.c.execute(
            "INSERT INTO undo (created_at, rows) VALUES (?1, ?2)",
            (&self.now, Value::Array(kept).to_string()),
        )?;
        let id = self.c.last_insert_rowid();
        self.c
            .execute("DELETE FROM undo WHERE id <= ?1", [id - UNDO_KEPT])?;
        db::bump(self.c)?;
        Ok(Some(id))
    }
}

const TABLES: [&str; 9] = [
    "vessels",
    "fleets",
    "certs",
    "cert_files",
    "items",
    "bookings",
    "booking_items",
    "ports",
    "notices",
];

/// Rows that point at something that is not there, and surveys asked for twice.
const BROKEN: &str = "SELECT
  (SELECT count(*) FROM certs WHERE vessel_id NOT IN (SELECT id FROM vessels) OR newer_id NOT IN (SELECT id FROM certs))
+ (SELECT count(*) FROM items WHERE vessel_id NOT IN (SELECT id FROM vessels) OR cert_id NOT IN (SELECT id FROM certs))
+ (SELECT count(*) FROM bookings WHERE vessel_id NOT IN (SELECT id FROM vessels))
+ (SELECT count(*) FROM ports WHERE vessel_id NOT IN (SELECT id FROM vessels))
+ (SELECT count(*) FROM cert_files WHERE cert_id NOT IN (SELECT id FROM certs))
+ (SELECT count(*) FROM booking_items WHERE booking_id NOT IN (SELECT id FROM bookings) OR item_id NOT IN (SELECT id FROM items))
+ (SELECT count(*) FROM (SELECT item_id FROM booking_items JOIN bookings b ON b.id = booking_id WHERE b.status IN ('requested', 'ongoing') GROUP BY item_id HAVING count(*) > 1))";

/// Takes one change back whole, or not at all when any of its rows was touched since.
pub fn undo(c: &Connection, id: i64) -> Out<()> {
    let kept: Option<String> =
        db::one(c, "SELECT rows FROM undo WHERE id = ?1", [id], |r| r.get(0))?;
    let kept: Vec<Value> = kept
        .and_then(|s| serde_json::from_str(&s).ok())
        .ok_or_else(|| user("error.undo_gone"))?;
    let changed = || user("error.undo_changed");
    // The count and the time of a change are not what the person sees; taking back two changes in a row needs them left out.
    let shown = |row: Option<&Map<String, Value>>| {
        row.map(|m| {
            let mut m = m.clone();
            m.remove("rev");
            m.remove("updated_at");
            m
        })
    };
    let mut back = vec![];
    for one in &kept {
        let table = one["table"].as_str().unwrap_or_default();
        let known = TABLES.iter().find(|t| **t == table).ok_or_else(changed)?;
        let row = one["id"].as_i64().ok_or_else(changed)?;
        let now = image(c, known, row)?;
        if shown(now.as_ref()) != shown(one["after"].as_object()) {
            return Err(changed());
        }
        let rev = now
            .as_ref()
            .map_or(0, |m| m.get("rev").and_then(Value::as_i64).unwrap_or(0));
        c.execute(&format!("DELETE FROM {known} WHERE id = ?1"), [row])?;
        if let Some(before) = one["before"].as_object() {
            back.push((*known, before.clone(), rev));
        }
    }
    for (table, mut row, rev) in back {
        if let Some(was) = row.get("rev").and_then(Value::as_i64) {
            row.insert("rev".into(), json!(was.max(rev) + 1));
        }
        let names: Vec<&String> = row.keys().collect();
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            names
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            vec!["?"; row.len()].join(", ")
        );
        c.execute(&sql, params_from_iter(row.values().map(to_sql)))
            .map_err(|e| match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::ConstraintViolation) => changed(),
                _ => e.into(),
            })?;
    }
    if db::count(c, BROKEN, [])? > 0 {
        return Err(changed());
    }
    c.execute("DELETE FROM undo WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(())
}

impl Cert {
    pub fn terms(&self) -> crate::rules::Terms {
        crate::rules::Terms {
            kind: self.kind.clone(),
            form: self.form.clone(),
            issued: self.issued,
            expires: self.expires,
            cycle: self.cycle.filter(|_| self.cycle_manual),
            extended: self.extended,
        }
    }
}
