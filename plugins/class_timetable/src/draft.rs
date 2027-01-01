//! What was read from a text, until the person puts it into the timetable, and how to take it out again.
//! `data` holds the read values as corrected; whether they clash with the timetable is worked out each time they are looked at.
use crate::app::App;
use crate::course::{self, Course, Time, hit, when};
use crate::day::Now;
use crate::form::{self, Wrong, clip, same, text};
use crate::item::{self, Item};
use crate::reader::{self, Ctx, LETTERS};
use crate::rpc::{Out, Rpc, user};
use crate::{db, semester};
use rusqlite::{Connection, Row};
use serde_json::{Map, Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const HEAD: usize = 80;
const GIVE_UP_TRIES: usize = 60;
const GIVE_UP_WAIT: Duration = Duration::from_secs(5);
const COLS: &str = "id, semester, text, cut, state, run, error, data, applied, created_at, applied_at";

pub struct Draft {
    pub id: i64,
    pub semester: i64,
    pub text: String,
    pub cut: bool,
    pub state: String,
    run: String,
    error: Option<String>,
    data: Value,
    applied: Value,
    created_at: i64,
    applied_at: Option<i64>,
}

fn from_row(r: &Row) -> rusqlite::Result<Draft> {
    let json = |n: usize| r.get::<_, Option<String>>(n).map(|s| s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null));
    Ok(Draft {
        id: r.get(0)?,
        semester: r.get(1)?,
        text: r.get(2)?,
        cut: r.get(3)?,
        state: r.get(4)?,
        run: r.get(5)?,
        error: r.get(6)?,
        data: json(7)?,
        applied: json(8)?,
        created_at: r.get(9)?,
        applied_at: r.get(10)?,
    })
}

/// Of every semester, the latest first.
pub fn list(c: &Connection) -> Out<Vec<Draft>> {
    Ok(db::all(c, &format!("SELECT {COLS} FROM drafts ORDER BY id DESC"), [], from_row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Draft>> {
    Ok(db::one(c, &format!("SELECT {COLS} FROM drafts WHERE id = ?1"), [id], from_row)?)
}

fn rows<'a>(data: &'a Value, k: &str) -> &'a [Value] {
    data[k].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

// ---------- reading ----------

fn free_to_read(c: &Connection) -> Out<()> {
    match db::count(c, "SELECT count(*) FROM drafts WHERE state = 'reading'", [])? {
        0 => Ok(()),
        _ => Err(user("error.reading")),
    }
}

fn new_run(id: i64) -> String {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{id}-{at:x}")
}

/// Keeps the text and reads it in the background.
pub fn start(app: &Arc<App>, semester: i64, text: &str, cut: bool) -> Out<i64> {
    let text = text.trim();
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > LETTERS {
        return Err(user("error.too_long"));
    }
    let e = app.env();
    let sample = crate::LANGS.iter().any(|l| same(&e.texts.t(l, "sample.text", &[])) == same(text));
    let mut c = app.db()?;
    let tx = c.transaction()?;
    free_to_read(&tx)?;
    form::there(semester::get(&tx, semester)?)?;
    let id = db::new_id(&tx)?;
    let run = new_run(id);
    tx.execute(
        "INSERT INTO drafts (id, semester, text, cut, sample, state, run, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'reading', ?6, ?7)",
        (id, semester, text, cut, sample, &run, app.now().ms),
    )?;
    db::bump(&tx)?;
    tx.commit()?;
    go(app, id, run);
    Ok(id)
}

/// Reads a text again. What was corrected is lost.
pub fn again(app: &Arc<App>, id: i64) -> Out<i64> {
    let run = app.write(|c| empty(c, id))?;
    go(app, id, run);
    Ok(id)
}

/// Makes a draft ready to be read again. `go` starts the reading with the run this gives, once it is saved.
pub fn empty(c: &Connection, id: i64) -> Out<String> {
    let d = form::there(get(c, id)?)?;
    free_to_read(c)?;
    form::there(Some(()).filter(|()| ["ready", "failed"].contains(&d.state.as_str())))?;
    let run = new_run(id);
    c.execute("UPDATE drafts SET state = 'reading', run = ?2, error = NULL, data = NULL WHERE id = ?1", (id, &run))?;
    db::bump(c)?;
    Ok(run)
}

pub fn stop(c: &Connection, id: i64) -> Out<i64> {
    form::there(get(c, id)?)?;
    c.execute("UPDATE drafts SET state = 'failed', error = 'error.stopped' WHERE id = ?1 AND state = 'reading'", [id])?;
    db::bump(c)?;
    Ok(id)
}

/// What was being read when the app went away. Only the app's own process may do this: the MCP server opens the same file.
pub fn close_left(c: &Connection) -> Out<()> {
    if c.execute("UPDATE drafts SET state = 'failed', error = 'error.closed' WHERE state = 'reading'", [])? > 0 {
        db::bump(c)?;
    }
    Ok(())
}

pub fn go(app: &Arc<App>, id: i64, run: String) {
    let app = app.clone();
    thread::spawn(move || {
        let answer = catch_unwind(AssertUnwindSafe(|| look(&app, id))).unwrap_or(Ok(None));
        let saved = answer.and_then(|a| catch_unwind(AssertUnwindSafe(|| finish(&app, id, &run, a))).unwrap_or_else(|_| Err(user("error.failed"))));
        if let Err(e) = saved {
            eprintln!("draft {id}: {e:?}");
            give_up(&app, id, &run);
        }
    });
}

/// A draft left as reading would keep every other text from being read. The file can be locked or the disk full, so it is tried again.
fn give_up(app: &App, id: i64, run: &str) {
    for _ in 0..GIVE_UP_TRIES {
        let failed = app.write(|c| {
            c.execute("UPDATE drafts SET state = 'failed', error = 'error.storage' WHERE id = ?1 AND run = ?2 AND state = 'reading'", (id, run))?;
            Ok(db::bump(c)?)
        });
        match failed {
            Ok(()) => return,
            Err(e) => eprintln!("draft {id}: {e:?}"),
        }
        thread::sleep(GIVE_UP_WAIT);
    }
}

fn look(app: &App, id: i64) -> Out<Option<Value>> {
    let (d, s, courses) = {
        let c = app.db()?;
        let d = form::there(get(&c, id)?)?;
        let s = form::there(semester::get(&c, d.semester)?)?;
        let courses = course::list(&c, s.id)?;
        (d, s, courses)
    };
    Ok(reader::read(app, &d.text, &s, &courses, app.now().day))
}

/// Keeps the answer, unless the reading was stopped, started again or deleted meanwhile.
fn finish(app: &App, id: i64, run: &str, answer: Option<Value>) -> Out<()> {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let Some(d) = get(&tx, id)?.filter(|d| d.state == "reading" && d.run == run) else { return Ok(()) };
    let s = form::there(semester::get(&tx, d.semester)?)?;
    let e = app.env();
    let (data, error) = match &answer {
        Some(a) => {
            let (courses, items) = (course::list(&tx, s.id)?, item::list(&tx, s.id)?);
            let week = e.texts.t(&e.lang, "week.number", &[]);
            let data = Ctx { text: &d.text, semester: &s, courses: &courses, items: &items, week: &week }.draft(a);
            let empty = rows(&data, "courses").is_empty() && rows(&data, "items").is_empty();
            (data, empty.then_some("error.empty"))
        }
        None => (Value::Null, Some("error.model")),
    };
    let state = if error.is_some() { "failed" } else { "ready" };
    tx.execute("UPDATE drafts SET state = ?2, error = ?3, data = ?4 WHERE id = ?1", (id, state, error, answer.is_some().then(|| data.to_string())))?;
    db::bump(&tx)?;
    Ok(tx.commit()?)
}

// ---------- looking ----------

/// Where an item's course leads: a course that is there, one the draft would make, or none.
#[derive(PartialEq)]
enum Of {
    There(i64),
    New(i64),
    None,
}

fn course_of(v: &Value, drafted: &[Value], courses: &[Course]) -> Of {
    let Some((kind, id)) = v.as_str().and_then(|s| Some((s.get(..1)?, s.get(1..)?.parse::<i64>().ok()?))) else { return Of::None };
    if kind == "c" {
        return courses.iter().find(|c| c.id == id).map_or(Of::None, |c| Of::There(c.id));
    }
    let Some(d) = drafted.iter().find(|d| d["n"] == id) else { return Of::None };
    match courses.iter().find(|c| c.is(str_of(d, "name"))) {
        Some(c) => Of::There(c.id),
        None => Of::New(id),
    }
}

/// The same course, kind and day, and for an assignment the same title.
pub fn item_exists(v: &Value, drafted: &[Value], courses: &[Course], items: &[Item]) -> bool {
    let course = match course_of(&v["course"], drafted, courses) {
        Of::New(_) => return false,
        Of::There(id) => Some(id),
        Of::None => None,
    };
    let date = form::date(&v["date"]).unwrap_or(None);
    items.iter().any(|i| i.course == course && v["kind"] == i.kind.as_str() && i.date == date && (i.kind == "exam" || same(&i.title) == same(str_of(v, "title"))))
}

fn on(v: &Value) -> bool {
    v["on"] == true
}

/// The times a course of the draft would get, with their rows. The ones that cannot be read are left out.
fn chosen_times(d: &Value) -> Vec<(usize, Time)> {
    rows(d, "times").iter().enumerate().filter(|(_, t)| on(t)).filter_map(|(n, t)| Some((n, course::read_time(n, t).ok()?))).collect()
}

/// `keep` or `replace`. Until the person says which, a course without times gets them and one with times keeps its own.
fn times_do(d: &Value, there: Option<&Course>) -> &'static str {
    match d["times_do"].as_str() {
        Some("replace") => "replace",
        Some(_) => "keep",
        None if there.is_some_and(|c| c.times.is_empty()) => "replace",
        None => "keep",
    }
}

fn replaces(d: &Value, there: &Course) -> bool {
    times_do(d, Some(there)) == "replace" && rows(d, "times").iter().any(on)
}

/// The timetable as it would be with the draft in it.
struct Placed {
    /// The course and the row of the draft it comes from.
    from: Option<(i64, usize)>,
    name: String,
    time: Time,
}

fn picture(data: &Value, courses: &[Course]) -> Vec<Placed> {
    let drafted = rows(data, "courses");
    let there = |d: &Value| courses.iter().find(|c| c.is(str_of(d, "name")));
    let replaced: Vec<i64> = drafted.iter().filter(|d| on(d)).filter_map(|d| there(d).filter(|c| replaces(d, c)).map(|c| c.id)).collect();
    let mut all = vec![];
    for c in courses.iter().filter(|c| !replaced.contains(&c.id)) {
        all.extend(c.times.iter().map(|t| Placed { from: None, name: c.name.clone(), time: t.clone() }));
    }
    for d in drafted.iter().filter(|d| on(d) && there(d).is_none_or(|c| replaces(d, c))) {
        let n = d["n"].as_i64().unwrap_or(0);
        all.extend(chosen_times(d).into_iter().map(|(row, time)| Placed { from: Some((n, row)), name: str_of(d, "name").into(), time }));
    }
    all
}

fn conflict(all: &[Placed], n: i64, row: usize, t: &Time) -> Value {
    all.iter().find(|p| p.from != Some((n, row)) && p.time.hits(t)).map_or(Value::Null, |p| hit(&p.name, &p.time))
}

fn head(text: &str) -> String {
    clip(&text.split_whitespace().collect::<Vec<_>>().join(" "), HEAD)
}

impl Draft {
    pub fn open(&self) -> bool {
        ["reading", "ready", "failed"].contains(&self.state.as_str())
    }

    pub fn head(&self) -> String {
        head(&self.text)
    }

    /// The read values as corrected, to tell whether they changed.
    pub fn kept(&self) -> String {
        self.data.to_string()
    }

    pub fn json(&self, c: &Connection) -> Out<Value> {
        let s = form::there(semester::get(c, self.semester)?)?;
        let mut v = json!({ "id": self.id, "state": self.state, "semester": s.id, "semester_name": s.name, "created_at": self.created_at, "cut": self.cut, "error": self.error,
            "dropped": self.data["dropped"].as_i64().unwrap_or(0), "left_out": self.data["left_out"].as_i64().unwrap_or(0), "missed_lines": rows(&self.data, "missed_lines"), "blocked": false, "head": self.head(), "courses": [], "items": [] });
        if self.state == "ready" {
            let (courses, items) = (course::list(c, s.id)?, item::list(c, s.id)?);
            let (drafted, blocked) = self.courses(&courses);
            v["items"] = rows(&self.data, "items").iter().map(|i| shown_item(i, rows(&self.data, "courses"), &courses, &items)).collect();
            v["courses"] = json!(drafted);
            v["blocked"] = json!(blocked);
        }
        Ok(v)
    }

    fn courses(&self, courses: &[Course]) -> (Vec<Value>, bool) {
        let all = picture(&self.data, courses);
        let mut blocked = false;
        let shown = rows(&self.data, "courses").iter().map(|d| {
            let there = courses.iter().find(|c| c.is(str_of(d, "name")));
            let choice = times_do(d, there);
            let keep = there.is_some() && choice != "replace";
            let read: Vec<Time> = rows(d, "times").iter().filter_map(|t| course::read_time(0, t).ok()).collect();
            let mut d = d.clone();
            let (n, on_) = (d["n"].as_i64().unwrap_or(0), on(&d));
            for (row, t) in d["times"].as_array_mut().into_iter().flatten().enumerate() {
                let found = course::read_time(row, t).ok().filter(|_| !keep).map_or(Value::Null, |time| conflict(&all, n, row, &time));
                blocked |= on_ && on(t) && !found.is_null();
                t["conflict"] = found;
            }
            d["exists"] = json!(there.map(|c| c.id));
            d["times_do"] = json!(choice);
            d["differ"] = json!(there.is_some_and(|c| !read.is_empty() && when(&read) != when(&c.times)));
            d
        });
        let shown = shown.collect();
        (shown, blocked)
    }

    /// One that was put in or thrown away.
    pub fn past(&self, c: &Connection) -> Out<Value> {
        let s = form::there(semester::get(c, self.semester)?)?;
        Ok(json!({ "id": self.id, "state": self.state, "semester": s.id, "semester_name": s.name, "created_at": self.created_at, "applied_at": self.applied_at, "head": self.head(),
            "made": self.applied["made"] }))
    }
}

fn shown_item(i: &Value, drafted: &[Value], courses: &[Course], items: &[Item]) -> Value {
    let mut v = i.clone();
    v["exists"] = json!(item_exists(i, drafted, courses, items));
    if v["date"].is_null() {
        let key = if v["kind"] == "exam" { "check.no_date" } else { "check.no_due" };
        if let Some(checks) = v["checks"].as_array_mut() {
            checks.push(json!({ "key": key, "vars": {} }));
        }
    }
    v
}

// ---------- correcting ----------

/// A number stays as it was written, even out of bounds: putting the draft in says what is wrong with it.
fn number(v: &Value) -> Value {
    json!(v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()))
}

/// What is there and cannot be read. Taken as empty, it would wipe out the value the draft has.
fn unreadable_course(v: &Value) -> Vec<Wrong> {
    let mut wrong = vec![];
    if !form::empty(&v["credits"]) && number(&v["credits"]).is_null() {
        wrong.push(Wrong::new("credits", "bad.credits"));
    }
    for (row, t) in rows(v, "times").iter().enumerate() {
        let day = t["day"].is_null() || t["day"].as_i64().is_some_and(|d| (1..=7).contains(&d));
        if !day || ["start", "end"].iter().any(|k| form::time(&t[*k]).is_err()) {
            wrong.push(Wrong::new("times", "bad.time").row(row));
        }
    }
    wrong
}

fn unreadable_item(v: &Value) -> Vec<Wrong> {
    let mut wrong = vec![];
    if form::date(&v["date"]).is_err() {
        wrong.push(Wrong::new("date", "bad.date"));
    }
    wrong.extend(["time", "end_time"].into_iter().filter(|k| form::time(&v[*k]).is_err()).map(|k| Wrong::new(k, "bad.time")));
    if !form::empty(&v["weight"]) && number(&v["weight"]).is_null() {
        wrong.push(Wrong::new("weight", "bad.weight"));
    }
    wrong
}

fn clock(v: &Value) -> Value {
    crate::day::json_time(form::time(v).unwrap_or(None))
}

fn correct_time(v: &Value, was: &[Value]) -> Value {
    let day = v["day"].as_i64().filter(|d| (1..=7).contains(d));
    let mut t = json!({ "day": day, "start": clock(&v["start"]), "end": clock(&v["end"]), "room": text(v, "room", course::ROOM), "on": v["on"] != false, "quote": "", "checks": [] });
    // The quote and the reasons are the draft's own, and a time that was changed is no longer worked out.
    let same_time = was.iter().find(|o| ["day", "start", "end"].iter().all(|k| o[k] == t[k]));
    if let Some(old) = same_time {
        t["checks"] = old["checks"].clone();
    }
    if let Some(old) = same_time.or_else(|| was.iter().find(|o| o["quote"] == v["quote"])) {
        t["quote"] = old["quote"].clone();
    }
    t
}

fn correct_course(d: &mut Value, v: &Value) {
    for (k, given) in v.as_object().into_iter().flatten() {
        match k.as_str() {
            "on" => d[k] = json!(given == true),
            "name" => {
                d[k] = json!(text(v, k, course::NAME));
                d["name_in_text"] = json!(true);
            }
            "teacher" => d[k] = json!(text(v, k, course::TEACHER)),
            "grading" => d[k] = json!(text(v, k, course::GRADING)),
            "credits" => d[k] = number(given),
            "times_do" if !given.is_null() => d[k] = json!(if given == "replace" { "replace" } else { "keep" }),
            "times" => d[k] = rows(v, "times").iter().map(|t| correct_time(t, rows(d, "times"))).collect(),
            _ => {}
        }
    }
}

fn correct_item(d: &mut Value, v: &Value, course: impl Fn(&Value) -> Value) {
    let was = d.clone();
    for (k, given) in v.as_object().into_iter().flatten() {
        match k.as_str() {
            "on" => d[k] = json!(given == true),
            "kind" => d[k] = json!(if given == "exam" { "exam" } else { "task" }),
            "title" => d[k] = json!(text(v, k, item::TITLE)),
            "course" => d[k] = course(given),
            "date" => d[k] = crate::day::json_day(form::date(given).unwrap_or(None)),
            "time" | "end_time" => d[k] = clock(given),
            "place" => d[k] = json!(text(v, k, item::PLACE)),
            "scope" => d[k] = json!(text(v, k, item::SCOPE)),
            "weight" => d[k] = number(given),
            "memo" => d[k] = json!(text(v, k, item::MEMO)),
            _ => {}
        }
    }
    if d["kind"] == "task" {
        d["end_time"] = Value::Null;
    }
    // An exam without its day would be missed.
    if d["kind"] == "exam" && d["date"].is_null() {
        d["on"] = json!(false);
    }
    let (moved, retimed) = (d["date"] != was["date"], d["time"] != was["time"] || d["end_time"] != was["end_time"]);
    if let Some(checks) = d["checks"].as_array_mut() {
        checks.retain(|c| if c["key"] == "check.class_time" { !retimed } else { !moved });
    }
}

fn ready(c: &Connection, id: i64) -> Out<Draft> {
    form::there(get(c, id)?.filter(|d| d.state == "ready"))
}

/// The first row `args` names that the draft does not have.
fn missing_row(d: &Draft, args: &Value) -> Option<String> {
    let lost = |(k, of): (&str, &str)| rows(args, k).iter().find(|v| !rows(&d.data, k).iter().any(|x| x["n"] == v["n"])).map(|v| format!("{of} n={}", v["n"]));
    [("courses", "course"), ("items", "item")].into_iter().find_map(lost)
}

fn without_course(d: &Draft, v: &Value, courses: &[Course]) -> bool {
    !form::empty(&v["course"]) && course_of(&v["course"], rows(&d.data, "courses"), courses) == Of::None
}

/// The first row or course `args` names that is not there.
pub fn missing(c: &Connection, id: i64, args: &Value) -> Out<Option<String>> {
    let d = ready(c, id)?;
    let courses = course::list(c, d.semester)?;
    Ok(missing_row(&d, args).or_else(|| rows(args, "items").iter().find(|v| without_course(&d, v, &courses)).map(|v| format!("course {}", v["course"]))))
}

pub fn update(c: &Connection, id: i64, args: &Value) -> Rpc {
    let mut d = ready(c, id)?;
    if missing_row(&d, args).is_some() {
        return Err(user("error.gone"));
    }
    let courses = course::list(c, d.semester)?;
    let mut wrong: Vec<Value> = rows(args, "courses").iter().flat_map(|v| unreadable_course(v).into_iter().map(|w| wrong_in("course", &v["n"], &w))).collect();
    wrong.extend(rows(args, "items").iter().flat_map(|v| unreadable_item(v).into_iter().map(|w| wrong_in("item", &v["n"], &w))));
    let gone = rows(args, "items").iter().filter(|v| without_course(&d, v, &courses));
    wrong.extend(gone.map(|v| wrong_in("item", &v["n"], &Wrong::new("course", "bad.course"))));
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    let shown = [("course", d.courses(&courses).0, "courses"), ("item", rows(&d.data, "items").to_vec(), "items")];
    let moved = |(of, now, k): &(&str, Vec<Value>, &str)| -> Vec<Value> {
        let of_row = |v: &Value| now.iter().find(|x| x["n"] == v["n"]).map(|x| form::moved(x, v)).unwrap_or_default();
        rows(args, k).iter().flat_map(|v| of_row(v).into_iter().map(|f| json!({ "of": of, "n": v["n"], "field": f }))).collect()
    };
    let moved: Vec<Value> = shown.iter().flat_map(moved).collect();
    if !moved.is_empty() {
        return Ok(json!({ "moved": moved }));
    }
    let there = |d: &Value| courses.iter().find(|c| c.is(str_of(d, "name"))).map(|c| c.id);
    for v in rows(args, "courses") {
        if let Some(one) = d.data["courses"].as_array_mut().into_iter().flatten().find(|x| x["n"] == v["n"]) {
            let was = there(one);
            correct_course(one, v);
            // What was chosen for one course does not hold for another.
            if there(one) != was && v["times_do"].is_null() {
                one["times_do"] = Value::Null;
            }
        }
    }
    let drafted = rows(&d.data, "courses").to_vec();
    let known = |v: &Value| if course_of(v, &drafted, &courses) == Of::None { Value::Null } else { v.clone() };
    for v in rows(args, "items") {
        if let Some(one) = d.data["items"].as_array_mut().into_iter().flatten().find(|x| x["n"] == v["n"]) {
            correct_item(one, v, known);
        }
    }
    c.execute("UPDATE drafts SET data = ?2 WHERE id = ?1", (id, d.data.to_string()))?;
    db::bump(c)?;
    d.json(c)
}

// ---------- putting it in ----------

fn wrong_in(of: &str, n: &Value, w: &Wrong) -> Value {
    form::over(w.json(), &json!({ "of": of, "n": n }))
}

fn wrong_course(d: &Value, before: &[&Value], there: Option<&Course>, all: &[Placed]) -> Vec<Wrong> {
    let mut wrong = vec![];
    let name = str_of(d, "name");
    if name.is_empty() {
        wrong.push(Wrong::new("name", "bad.name"));
    } else if before.iter().any(|b| same(str_of(b, "name")) == same(name)) {
        wrong.push(Wrong::new("name", "bad.same_name"));
    }
    if form::credits(&d["credits"]).is_err() {
        wrong.push(Wrong::new("credits", "bad.credits"));
    }
    if there.is_none_or(|c| replaces(d, c)) {
        let n = d["n"].as_i64().unwrap_or(0);
        for (row, t) in rows(d, "times").iter().enumerate().filter(|(_, t)| on(t)) {
            match course::read_time(row, t) {
                Err(w) => wrong.extend(w),
                Ok(time) => {
                    let vars = conflict(all, n, row, &time);
                    if !vars.is_null() {
                        wrong.push(Wrong { vars, ..Wrong::new("times", "bad.overlap").row(row) });
                    }
                }
            }
        }
        if rows(d, "times").iter().filter(|t| on(t)).count() > course::TIMES {
            wrong.push(Wrong::new("times", "bad.times_many"));
        }
    }
    wrong
}

/// Fills the empty fields of a course that is there. Gives what changed, as `[before, after]`.
fn fill(c: &Connection, was: &Course, d: &Value) -> Out<Option<Value>> {
    let mut now = was.clone();
    let mut set = Map::new();
    let (teacher, grading) = (text(d, "teacher", course::TEACHER), text(d, "grading", course::GRADING));
    if was.teacher.is_empty() && !teacher.is_empty() {
        set.insert("teacher".into(), json!(["", teacher]));
        now.teacher = teacher;
    }
    if was.grading.is_empty() && !grading.is_empty() {
        set.insert("grading".into(), json!(["", grading]));
        now.grading = grading;
    }
    if let (None, Some(n)) = (was.credits, form::credits(&d["credits"]).unwrap_or(None)) {
        set.insert("credits".into(), json!([null, n]));
        now.credits = Some(n);
    }
    let times: Vec<Time> = chosen_times(d).into_iter().map(|(_, t)| t).collect();
    if replaces(d, was) && times != was.times {
        now.times = times;
    }
    if now == *was {
        return Ok(None);
    }
    course::save(c, &now)?;
    if now.times != was.times {
        let list = |x: &Course| x.times.iter().map(Time::json).collect::<Vec<_>>();
        // As kept: the order of the rows is the timetable's.
        let kept = form::there(course::get(c, was.id)?)?;
        set.insert("times".into(), json!([list(was), list(&kept)]));
    }
    Ok(Some(json!({ "id": was.id, "set": set })))
}

pub fn apply(c: &Connection, id: i64, now: &Now) -> Rpc {
    let d = ready(c, id)?;
    let s = form::there(semester::get(c, d.semester)?)?;
    let mut courses = course::list(c, s.id)?;
    let all = picture(&d.data, &courses);
    let drafted: Vec<&Value> = rows(&d.data, "courses").iter().filter(|x| on(x)).collect();
    let mut wrong = vec![];
    for (n, one) in drafted.iter().enumerate() {
        let there = courses.iter().find(|x| x.is(str_of(one, "name")));
        wrong.extend(wrong_course(one, &drafted[..n], there, &all).iter().map(|w| wrong_in("course", &one["n"], w)));
    }
    let mut items = vec![];
    for one in rows(&d.data, "items").iter().filter(|x| on(x)) {
        let args = form::over(one.clone(), &json!({ "course": null }));
        match item::read(&Item::blank(s.id), &args) {
            Ok(i) => items.push((i, &one["course"])),
            Err(w) => wrong.extend(w.iter().map(|w| wrong_in("item", &one["n"], w))),
        }
    }
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    let there = courses.clone();
    let (mut made, mut filled, mut made_items) = (vec![], vec![], vec![]);
    // The course each row of the draft became.
    let mut became = vec![];
    for one in &drafted {
        if let Some(was) = there.iter().find(|x| x.is(str_of(one, "name"))) {
            filled.extend(fill(c, was, one)?);
            continue;
        }
        let new = Course {
            name: text(one, "name", course::NAME),
            teacher: text(one, "teacher", course::TEACHER),
            credits: form::credits(&one["credits"]).unwrap_or(None),
            grading: text(one, "grading", course::GRADING),
            times: chosen_times(one).into_iter().map(|(_, t)| t).collect(),
            ..course::blank(&s, &courses)
        };
        let new = Course { id: course::save(c, &new)?, ..new };
        became.push((one["n"].as_i64().unwrap_or(0), new.id));
        made.push(new.id);
        courses.push(new);
    }
    let exams = items.iter().filter(|(i, _)| i.kind == "exam").count();
    let tasks = items.len() - exams;
    for (i, of) in items {
        let course = match course_of(of, rows(&d.data, "courses"), &there) {
            Of::There(id) => Some(id),
            Of::New(n) => became.iter().find(|b| b.0 == n).map(|b| b.1),
            Of::None => None,
        };
        made_items.push(item::save(c, &Item { course, ..i })?);
    }
    let counts = json!({ "courses": made.len(), "changed": filled.len(), "tasks": tasks, "exams": exams });
    let applied = json!({ "made": counts, "courses": made, "items": made_items, "filled": filled });
    c.execute("UPDATE drafts SET state = 'applied', applied = ?2, applied_at = ?3 WHERE id = ?1", (id, applied.to_string(), now.ms))?;
    db::bump(c)?;
    Ok(counts)
}

// ---------- taking it out ----------

#[derive(Debug, Default)]
pub struct Undone {
    pub courses: Vec<Course>,
    pub items: Vec<Item>,
    /// Courses that stay because something else is in them.
    pub kept: usize,
    /// Courses whose times could not go back.
    pub times_kept: Vec<String>,
}

impl Undone {
    pub fn json(&self) -> Value {
        json!({ "courses": self.courses.len(), "items": self.items.len(), "kept": self.kept, "times_kept": self.times_kept })
    }
}

fn read_times(v: &Value) -> Vec<Time> {
    course::read_times(v).unwrap_or_default()
}

/// Only what still has the value the draft gave it goes back.
fn unfill(c: &Connection, semester: i64, filled: &[Value]) -> Out<Vec<String>> {
    let mut back = vec![];
    for f in filled {
        let Some(mut x) = course::get(c, f["id"].as_i64().unwrap_or(0))? else { continue };
        let set = &f["set"];
        if set["teacher"][1] == x.teacher.as_str() {
            x.teacher = String::new();
        }
        if set["grading"][1] == x.grading.as_str() {
            x.grading = String::new();
        }
        if x.credits.is_some() && set["credits"][1].as_f64() == x.credits {
            x.credits = None;
        }
        course::save(c, &x)?;
        if set["times"].is_array() && read_times(&set["times"][1]) == x.times {
            back.push((x.id, x.name, read_times(&set["times"][0])));
        }
    }
    // Two courses can have changed places, so all go back together, less the ones that then hit another.
    let mut kept = vec![];
    loop {
        let now = course::list(c, semester)?;
        let times = |x: &Course| back.iter().find(|b| b.0 == x.id).map_or(x.times.clone(), |b| b.2.clone());
        let hits = |b: &(i64, String, Vec<Time>)| now.iter().filter(|x| x.id != b.0).any(|x| times(x).iter().any(|t| b.2.iter().any(|o| o.hits(t))));
        let Some(n) = back.iter().position(hits) else { break };
        kept.push(back.remove(n).1);
    }
    for (id, _, times) in back {
        course::put_times(c, id, &times)?;
    }
    Ok(kept)
}

/// Takes out what the draft made. Asking what it would do is doing it in a transaction that is not kept.
pub fn undo(c: &Connection, id: i64) -> Out<Undone> {
    let d = form::there(get(c, id)?.filter(|d| d.state == "applied"))?;
    let ids = |k: &str| form::ids(&d.applied[k]);
    let mut out = Undone::default();
    for id in item::with_preps(c, &ids("items"))? {
        out.items.extend(item::get(c, id)?);
    }
    item::delete(c, &out.items.iter().map(|i| i.id).collect::<Vec<_>>())?;
    for id in ids("courses") {
        let Some(x) = course::get(c, id)? else { continue };
        if course::of_course(c, id)?.is_empty() {
            course::delete(c, id)?;
            out.courses.push(x);
        } else {
            out.kept += 1;
        }
    }
    out.times_kept = unfill(c, d.semester, rows(&d.applied, "filled"))?;
    c.execute("UPDATE drafts SET state = 'ready', applied = NULL, applied_at = NULL WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(out)
}

// ---------- keeping ----------

pub fn discard(c: &Connection, id: i64) -> Out<()> {
    form::there(get(c, id)?.filter(Draft::open))?;
    c.execute("UPDATE drafts SET state = 'discarded' WHERE id = ?1", [id])?;
    Ok(db::bump(c)?)
}

pub fn restore(c: &Connection, id: i64) -> Out<()> {
    form::there(get(c, id)?.filter(|d| d.state == "discarded"))?;
    // Without an error and without data it was still being read.
    c.execute("UPDATE drafts SET error = CASE WHEN data IS NULL THEN coalesce(error, 'error.stopped') ELSE error END WHERE id = ?1", [id])?;
    c.execute("UPDATE drafts SET state = CASE WHEN error IS NULL THEN 'ready' ELSE 'failed' END WHERE id = ?1", [id])?;
    Ok(db::bump(c)?)
}

pub fn delete(c: &Connection, id: i64) -> Out<()> {
    form::there(get(c, id)?)?;
    c.execute("DELETE FROM drafts WHERE id = ?1", [id])?;
    Ok(db::bump(c)?)
}
