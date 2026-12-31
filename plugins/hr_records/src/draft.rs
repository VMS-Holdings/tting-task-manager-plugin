//! What was read but not registered yet: one saved list of rows. What is wrong with a row is never saved, it is judged anew each time,
//! with every chosen row taken as done.
use crate::app::App;
use crate::book::{Attrs, Book, COMPANY, Kind, Move, Org, Person, Problem, Ref, Set, Status};
use crate::day::{self, Day};
use crate::edit::{self, NAME_MAX, Numbers, labels, leave_kind, problem, read_day, with};
use crate::rpc::{Out, Rpc, lock, s, user, user_n, too_big};
use crate::state::{self, plain};
use crate::table::{self, Table};
use crate::words::{Diff, Say};
use crate::{db, reader, sample};
use base64::Engine;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Sender, channel};
use std::thread;

const TEXT_MAX: usize = 4000;
const ROWS_MAX: usize = 1000;
/// Rows that are looked at once more after others were left out.
const AGAIN_MAX: usize = 30;
const INFO: [&str; 7] = ["name", "number", "email", "phone", "probation", "contract", "joined"];

/// One reading at a time. Its answer can come from the model or from the person who stops it.
pub struct Reading {
    id: u64,
    answer: Sender<Rpc>,
}

/// The table behind the rows, only in memory. `id` says which rows of the draft are its own.
#[derive(Clone)]
pub struct Held {
    id: u64,
    table: Table,
    apply: Day,
    /// Its rows as they were made, by `at`: what differs from them now is what a person did.
    made: HashMap<String, Value>,
    /// Its rows while the columns cannot be told.
    aside: Option<Vec<Value>>,
    /// The table that was there, until this one has its columns.
    before: Option<Box<Held>>,
}

/// What a person can change in a row, besides `set` and `info`.
const PARTS: [&str; 19] = [
    "on", "twin", "kind", "person", "name", "said", "date", "date_said", "org_said", "leave", "until", "reason", "title", "body", "quote", "labels", "flags", "candidates", "same",
];

// ---------- the saved list ----------

fn load(c: &Connection) -> Out<Value> {
    let d = db::setting(c, "draft")?;
    Ok(if d.is_object() { d } else { blank() })
}

fn blank() -> Value {
    json!({ "seq": 0, "title": null, "note": "", "dropped": 0, "private": false, "table": null, "new_orgs": [], "rows": [], "left": 0 })
}

fn rows_of(d: &Value) -> &[Value] {
    d["rows"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn rows_mut(d: &mut Value) -> &mut Vec<Value> {
    if !d["rows"].is_array() {
        d["rows"] = json!([]);
    }
    d["rows"].as_array_mut().expect("just made")
}

/// The keys of an input row, cleaned. `t` is the table it came from, `at` its place there, `src` how it came.
/// `twin`: the same as a row before it.
fn take(v: &Value, id: String, src: &str, sample: bool) -> Value {
    let mut row = json!({
        "id": id, "src": src, "sample": sample, "on": v["on"].as_bool().unwrap_or(true), "person": v["person"], "labels": labels(&v["labels"]),
        "set": {}, "info": {}, "flags": v["flags"].as_array().cloned().unwrap_or_default(), "candidates": v["candidates"].as_array().cloned().unwrap_or_default(),
        "same": v["same"] == json!(true), "at": v["at"], "twin": false,
    });
    for k in ["kind", "name", "said", "date", "date_said", "org_said", "leave", "until", "reason", "title", "body", "quote"] {
        row[k] = json!(s(v, k));
    }
    lay(&mut row, &json!({ "set": v["set"], "info": v["info"] }));
    row
}

/// Lays `set` and `info` over those of a row.
fn lay(row: &mut Value, patch: &Value) {
    let given = &patch["set"];
    let mut set = Set::of(given).json();
    if let Some(key) = given["org"].as_str().filter(|o| o.starts_with("n:")) {
        set["org"] = json!(key);
    }
    for (k, v) in set.as_object().into_iter().flatten() {
        row["set"][k] = v.clone();
    }
    for (k, v) in patch["info"].as_object().into_iter().flatten().filter(|(k, _)| INFO.contains(&k.as_str())) {
        let text = v.as_str().map(str::trim).unwrap_or_default();
        row["info"][k] = json!(text);
    }
}

/// Puts input rows at the end of the list, and makes the orgs of a table that are not there yet.
fn put(d: &mut Value, book: &Book, rows: &[Value], src: &str, table: Option<u64>, sample: bool) -> Out<()> {
    if rows_of(d).len() + rows.len() > ROWS_MAX {
        return Err(user_n("error.too_many_rows", rows_of(d).len() + rows.len()));
    }
    let mut seq = d["seq"].as_u64().unwrap_or(0);
    let mut seen = HashSet::new();
    for v in rows {
        seq += 1;
        let mut row = take(v, format!("d{seq}"), src, sample);
        row["t"] = json!(table);
        let path: Vec<String> = v["org_path"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        if row["set"].get("org").is_none() && !path.is_empty() {
            match org_of_path(d, book, &path) {
                Some(org) => row["set"]["org"] = org,
                None => row["org_said"] = json!(path.last()),
            }
        }
        name_org(d, &row["set"]["org"]);
        if !seen.insert(with(with(row.clone(), "id", Value::Null), "at", Value::Null).to_string()) {
            (row["on"], row["twin"]) = (json!(false), json!(true));
        }
        rows_mut(d).push(row);
    }
    d["seq"] = json!(seq);
    Ok(())
}

fn new_orgs(d: &Value) -> &[Value] {
    d["new_orgs"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn new_org_at<'a>(d: &'a Value, key: &Value) -> Option<&'a Value> {
    new_orgs(d).iter().find(|o| o["key"] == *key)
}

/// `as` and `up` are the name and the parent it was made with, to know it by when the person has changed them.
fn make_org(d: &mut Value, name: &str, parent: Value) -> Value {
    let mut key = format!("n:{name}");
    while new_org_at(d, &json!(key)).is_some() {
        key.push('\'');
    }
    if !d["new_orgs"].is_array() {
        d["new_orgs"] = json!([]);
    }
    d["new_orgs"].as_array_mut().expect("just made").push(json!({ "key": key, "name": name, "parent": parent, "as": name, "up": parent }));
    json!(key)
}

/// `n:이름` stands for a new org under the company the first time it is written.
fn name_org(d: &mut Value, key: &Value) {
    let Some(name) = key.as_str().and_then(|k| k.strip_prefix("n:")).map(str::trim).filter(|n| !n.is_empty()) else { return };
    if new_org_at(d, key).is_none() {
        d["new_orgs"].as_array_mut().into_iter().for_each(|l| l.push(json!({ "key": key, "name": name, "parent": COMPANY, "as": name, "up": COMPANY })));
    }
}

/// The org of a table's path, made if it has to be. None: its first name fits several.
fn org_of_path(d: &mut Value, book: &Book, path: &[String]) -> Option<Value> {
    let mut at = json!(COMPANY);
    let company = book.org(COMPANY).map(|o| plain(&o.name));
    for (n, name) in path.iter().enumerate() {
        let want = plain(name);
        if n == 0 && Some(&want) == company.as_ref() {
            continue;
        }
        let saved = book.orgs.iter().filter(|o| o.id != COMPANY).map(|o| (json!(o.id), &o.name, json!(o.parent)));
        let made: Vec<(Value, String, Value)> = new_orgs(d).iter().flat_map(|o| [("as", "up"), ("name", "parent")].map(|(name, up)| (o["key"].clone(), s(o, name), o[up].clone()))).collect();
        let mut named: Vec<(Value, Value)> = saved.filter(|(_, x, _)| plain(x) == want).map(|(id, _, up)| (id, up)).chain(made.into_iter().filter(|(_, x, _)| plain(x) == want).map(|(id, _, up)| (id, up))).collect();
        let below = named.iter().find(|(_, up)| *up == at).map(|(id, _)| id.clone());
        named.dedup_by(|b, a| a.0 == b.0);
        // A path may start in the middle of the chart.
        at = match (below, named.as_slice()) {
            (Some(id), _) => id,
            (None, [(id, _)]) if n == 0 => id.clone(),
            (None, [_, _, ..]) if n == 0 => return None,
            _ => make_org(d, name, at),
        };
    }
    Some(at)
}

// ---------- judging ----------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Who {
    Known(i64),
    /// Joins by this row of the same draft.
    Joins(usize),
    Nobody,
}

/// What a row will save. Ids after the last saved ones stand for what is not there yet.
enum Work {
    Hire(Box<Person>),
    Move(Box<Move>),
    Info(Value),
}

struct Row {
    id: String,
    wish: bool,
    on: bool,
    same: bool,
    /// The same as a row before it.
    twice: bool,
    sample: bool,
    kind: String,
    who: Who,
    name: String,
    date: Option<Day>,
    work: Work,
    by: Ref,
    org: Option<i64>,
    problems: Vec<Problem>,
    candidates: Vec<Value>,
}

/// Every row judged, and everything as it will be with the chosen ones.
pub struct Judged {
    rows: Vec<Row>,
    sim: Book,
    /// `sim` and the new orgs that no chosen row uses, to write their names.
    view: Book,
    /// Of the new orgs, by their ids in `sim`.
    keys: HashMap<i64, Value>,
    first: (i64, i64, i64),
}

fn day_of(row: &Value, by: Ref, out: &mut Vec<Problem>) -> Option<Day> {
    let said = s(row, "date_said");
    match read_day(&row["date"], by) {
        Ok(Some(d)) => return Some(d),
        Ok(None) if !said.is_empty() => out.push(problem("date_bad", by, vec![("text", said)])),
        Ok(None) => out.push(problem("date_missing", by, vec![])),
        Err(p) => out.push(p),
    }
    None
}

fn covers(have: &Set, want: &Set) -> bool {
    fn fits<T: PartialEq>(have: &Option<T>, want: &Option<T>) -> bool {
        want.is_none() || have == want
    }
    fits(&have.org, &want.org) && fits(&have.lead, &want.lead) && fits(&have.post, &want.post) && fits(&have.rank, &want.rank) && fits(&have.job, &want.job) && fits(&have.work, &want.work)
}

fn called(name: &str) -> String {
    let name = plain(name);
    ["님", "씨"].iter().find_map(|end| name.strip_suffix(end)).filter(|n| n.chars().count() > 1).map(String::from).unwrap_or(name)
}

fn candidate(say: &Say, book: &Book, p: &Person, today: Day) -> Value {
    let org = book.org_on(p, today.max(p.joined));
    json!({ "id": p.id, "name": p.name, "org_path": org.map(|o| say.path(book, o)), "number": p.number, "status_text": say.status(&book.status(p, today)) })
}

pub fn judge(say: &Say, book: &Book, d: &Value, today: Day) -> Judged {
    let raw = rows_of(d);
    let first = (
        book.orgs.iter().map(|o| o.id).max().unwrap_or(0) + 1,
        book.people.iter().map(|p| p.id).max().unwrap_or(0) + 1,
        book.moves.iter().map(|m| m.id).max().unwrap_or(0) + 1,
    );
    let place: HashMap<&str, i64> = new_orgs(d).iter().enumerate().filter_map(|(n, o)| Some((o["key"].as_str()?, first.0 + n as i64))).collect();
    let mut by_name: HashMap<String, Vec<&Person>> = HashMap::new();
    for p in &book.people {
        by_name.entry(plain(&p.name)).or_default().push(p);
    }
    let named = |name: &str| by_name.get(&called(name)).or_else(|| by_name.get(&plain(name))).map(Vec::as_slice).unwrap_or_default();
    let mut orgs_named: HashMap<String, Vec<i64>> = HashMap::new();
    for o in &book.orgs {
        orgs_named.entry(plain(&o.name)).or_default().push(o.id);
    }

    let mut rows: Vec<Row> = Vec::with_capacity(raw.len());
    for (n, r) in raw.iter().enumerate() {
        let kind = s(r, "kind");
        let by = match kind.as_str() {
            "hire" => Ref::Hire(first.1 + n as i64),
            _ => Ref::Move(first.2 + n as i64),
        };
        let mut problems = vec![];
        let mut set = Set::of(&r["set"]);
        let said = s(r, "org_said");
        let unknown = |org: String| problem("org_unknown", by, vec![("org", org)]);
        match &r["set"]["org"] {
            Value::String(key) => match place.get(key.as_str()) {
                Some(o) => set.org = Some(Some(*o)),
                None => problems.push(unknown(key.trim_start_matches("n:").into())),
            },
            Value::Number(o) if o.as_i64().is_none_or(|o| book.org(o).is_none()) => {
                set.org = None;
                problems.push(unknown(said));
            }
            Value::Null if !said.is_empty() => match orgs_named.get(&plain(&said)).map(Vec::as_slice) {
                Some([one]) => set.org = Some(Some(*one)),
                Some([_, _, ..]) => problems.push(problem("org_many", by, vec![("org", said)])),
                _ => problems.push(unknown(said)),
            },
            _ => {}
        }
        let org = set.org.flatten();
        let made = org.filter(|o| *o >= first.0).and_then(|o| new_orgs(d).get((o - first.0) as usize));
        if made.is_some_and(|o| s(o, "name").chars().count() > NAME_MAX) {
            problems.push(problem("too_long", by, vec![("field", "org".into()), ("n", NAME_MAX.to_string())]));
        }
        let name = Some(s(r, "name")).filter(|x| !x.is_empty()).unwrap_or_else(|| s(r, "said"));
        let date = if kind == "info" { None } else { day_of(r, by, &mut problems) };
        let work = match kind.as_str() {
            "hire" => {
                let mut p = Person {
                    id: first.1 + n as i64, name: name.clone(), number: None, joined: date.unwrap_or(today), base: Attrs::default(), email: String::new(),
                    phone: String::new(), probation: None, contract: None, memo: String::new(), labels: labels(&r["labels"]), quote: s(r, "quote"),
                    edited: false, batch: None, sample: r["sample"] == json!(true),
                };
                set.apply(&mut p.base);
                let mut info = r["info"].clone();
                info.as_object_mut().into_iter().for_each(|m| m.retain(|k, _| !matches!(k.as_str(), "joined" | "name")));
                problems.extend(edit::fill(&mut p, &info));
                problems.extend(edit::person_alone(&p));
                Work::Hire(Box::new(p))
            }
            "info" => Work::Info(r["info"].clone()),
            k => {
                let mut m = Move {
                    id: first.2 + n as i64, batch: 0, person: 0, kind: Kind::of(k).unwrap_or(Kind::Change), date: date.unwrap_or(today),
                    set: Set::default(), leave: String::new(), until: None, reason: String::new(), title: String::new(), body: String::new(),
                    labels: labels(&r["labels"]), quote: s(r, "quote"), edited: false, canceled: false,
                };
                match m.kind {
                    Kind::Change => m.set = set,
                    Kind::Leave => {
                        m.leave = leave_kind(&r["leave"]);
                        read_day(&r["until"], by).map_or_else(|e| problems.push(e), |d| m.until = d);
                    }
                    Kind::Exit => m.reason = s(r, "reason"),
                    Kind::Note => (m.title, m.body) = (s(r, "title"), s(r, "body")),
                    Kind::Return => {}
                }
                let alone = edit::move_alone(&m);
                // An org nobody knows is already a change to look at.
                let org_open = problems.iter().any(|p| p.code.starts_with("org_"));
                problems.extend(alone.into_iter().filter(|p| p.code != "nothing" || !org_open));
                Work::Move(Box::new(m))
            }
        };
        rows.push(Row {
            id: s(r, "id"), wish: r["on"] != json!(false), on: false, same: false, twice: false, sample: r["sample"] == json!(true), kind, who: Who::Nobody, name, date, work, by, org,
            problems, candidates: vec![],
        });
    }

    // Joining comes first: other rows may be about those people.
    let mut joins: HashMap<String, Vec<usize>> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut again = |n: usize, row: &Row, key: String| row.problems.is_empty() && if row.wish { !seen.insert(key) } else { raw[n]["twin"] == json!(true) && seen.contains(&key) };
    for (n, row) in rows.iter_mut().enumerate() {
        let Work::Hire(p) = &row.work else { continue };
        row.who = Who::Joins(n);
        let mut set = Set::of(&raw[n]["set"]);
        set.org = row.org.map(Some).or(set.org);
        let there = named(&p.name).iter().any(|x| {
            let fits = |a: &str, b: &str| a.is_empty() || a == b;
            Some(x.joined) == row.date && covers(&all(&x.base), &set)
                && fits(p.number.as_deref().unwrap_or_default(), x.number.as_deref().unwrap_or_default()) && fits(&p.email, &x.email)
        });
        let (name, key) = (called(&p.name), format!("{} {:?} {:?} {:?} {}", called(&p.name), row.date, p.base, p.number, p.email));
        row.twice = again(n, row, key) && !name.is_empty();
        row.same = !name.is_empty() && (there || row.twice);
        if !row.same && !name.is_empty() {
            joins.entry(name).or_default().push(n);
        }
    }
    let at: HashMap<String, usize> = raw.iter().enumerate().map(|(n, r)| (s(r, "id"), n)).collect();
    let joined: Vec<(Option<i64>, String)> = rows.iter().map(|r| (r.org, r.name.clone())).collect();
    for (n, row) in rows.iter_mut().enumerate().filter(|(_, r)| r.kind != "hire") {
        let r = &raw[n];
        let flag = |f: &str| r["flags"].as_array().is_some_and(|l| l.contains(&json!(f)));
        let linked = match &r["person"] {
            Value::Number(p) => p.as_i64().filter(|p| book.person(*p).is_some()).map(Who::Known),
            Value::String(key) => at.get(key).filter(|j| raw[**j]["kind"] == "hire").map(|j| Who::Joins(*j)),
            _ => None,
        };
        let new: &[usize] = joins.get(&called(&row.name)).map(Vec::as_slice).unwrap_or_default();
        let mut open: Vec<&Person> = r["candidates"].as_array().into_iter().flatten().filter_map(|p| book.person(p.as_i64()?)).collect();
        if open.is_empty() {
            open = named(&row.name).iter().copied().filter(|p| book.status(p, today) != Status::Left).collect();
        }
        let many = flag("who_many") || open.len() + new.len() > 1;
        row.who = match (linked, open.as_slice(), new) {
            (Some(who), ..) => who,
            _ if row.name.is_empty() => {
                row.problems.push(problem("name_missing", row.by, vec![]));
                Who::Nobody
            }
            (None, [p], []) if !many => Who::Known(p.id),
            (None, [], [j]) => Who::Joins(*j),
            (None, [], []) => {
                row.problems.push(problem("who_unknown", row.by, vec![("name", row.name.clone())]));
                Who::Nobody
            }
            _ => {
                row.problems.push(problem("who_many", row.by, vec![("name", row.name.clone())]));
                row.candidates = open.iter().map(|p| candidate(say, book, p, today)).collect();
                row.candidates.extend(new.iter().map(|j| {
                    let (org, name) = &joined[*j];
                    json!({ "id": s(&raw[*j], "id"), "name": name, "org_path": org.filter(|o| *o < first.0).map(|o| say.path(book, o)), "number": null, "status_text": say.w("status.planned") })
                }));
                Who::Nobody
            }
        };
        let (person, name) = match row.who {
            Who::Known(p) => (p, book.person(p).map(|p| p.name.clone()).unwrap_or_default()),
            Who::Joins(j) => (first.1 + j as i64, joined[j].1.clone()),
            Who::Nobody => (0, row.name.clone()),
        };
        if flag("who_check") && row.who != Who::Nobody {
            let said = Some(s(r, "said")).filter(|x| !x.is_empty()).unwrap_or_else(|| row.name.clone());
            row.problems.push(problem("who_check", row.by, vec![("said", said), ("name", name.clone())]));
        }
        row.name = name;
        match &mut row.work {
            Work::Move(m) => {
                m.person = person;
                let same = |x: &Move| {
                    (x.kind, x.date) == (m.kind, m.date)
                        && match m.kind {
                            Kind::Change => m.set != Set::default() && covers(&x.set, &m.set),
                            Kind::Leave => (x.until, &x.leave) == (m.until, &m.leave),
                            Kind::Note => x.title == m.title,
                            Kind::Return | Kind::Exit => true,
                        }
                };
                let there = row.date.is_some() && book.live(person).any(same);
                let key = format!("{person} {:?} {} {:?} {:?} {}", m.kind, m.date, m.set, m.until, m.title);
                row.twice = again(n, row, key);
                row.same = there || row.twice;
            }
            Work::Info(info) => {
                row.by = Ref::Hire(person);
                if let Some(p) = book.person(person) {
                    let mut now = p.clone();
                    row.problems.extend(edit::fill(&mut now, info));
                    row.problems.extend(edit::person_alone(&now));
                    row.same = row.problems.is_empty() && *p == now;
                }
                row.same |= r["same"] == json!(true);
            }
            Work::Hire(_) => {}
        }
        if row.same {
            row.problems.clear();
        }
    }
    choose(book, d, rows, first)
}

/// Every value of `a`, as a set.
fn all(a: &Attrs) -> Set {
    Set { org: Some(a.org), lead: Some(a.lead), post: Some(a.post.clone()), rank: Some(a.rank.clone()), job: Some(a.job.clone()), work: Some(a.work.clone()) }
}

/// Takes every chosen row as done, leaves out those that break a rule, and looks again until none does.
fn choose(book: &Book, d: &Value, mut rows: Vec<Row>, first: (i64, i64, i64)) -> Judged {
    let mut base = book.clone();
    base.batches.clear();
    let mut active: Vec<bool> = rows.iter().map(|r| r.wish && !r.same && r.problems.is_empty()).collect();
    let mut out: Vec<usize> = vec![];
    loop {
        while let Some(n) = (0..rows.len()).find(|n| active[*n] && matches!(rows[*n].who, Who::Joins(j) if !active[j])) {
            active[n] = false;
            rows[n].problems = vec![problem("who_unknown", rows[n].by, vec![("name", rows[n].name.clone())])];
        }
        let found = broken(&simulate(&base, d, &rows, &active, first), &rows, &active, first);
        if found.is_empty() {
            break;
        }
        for (n, problems) in found {
            active[n] = false;
            rows[n].problems = problems;
            out.push(n);
        }
    }
    // What stood in the way of a row may be gone with another row.
    out.sort_unstable();
    for n in out.into_iter().take(AGAIN_MAX) {
        if matches!(rows[n].who, Who::Joins(j) if j != n && !active[j]) {
            continue;
        }
        active[n] = true;
        let mut found = broken(&simulate(&base, d, &rows, &active, first), &rows, &active, first);
        match found.remove(&n) {
            Some(problems) => {
                rows[n].problems = problems;
                active[n] = false;
            }
            None if !found.is_empty() => active[n] = false,
            None => rows[n].problems.clear(),
        }
    }
    let sim = simulate(&base, d, &rows, &active, first).book;
    rows.iter_mut().zip(active).for_each(|(r, on)| r.on = on);
    let mut view = sim.clone();
    let mut keys = HashMap::new();
    for (n, o) in new_orgs(d).iter().enumerate() {
        let id = first.0 + n as i64;
        keys.insert(id, o["key"].clone());
        if view.org(id).is_none() {
            view.orgs.push(org_of_new(d, o, id, first.0, false));
        }
    }
    view.index();
    Judged { rows, sim, view, keys, first }
}

fn org_of_new(d: &Value, o: &Value, id: i64, first: i64, sample: bool) -> Org {
    let up = |v: &Value| v.as_i64().or_else(|| new_orgs(d).iter().position(|x| x["key"] == *v).map(|n| first + n as i64));
    Org { id, name: s(o, "name"), parent: up(&o["parent"]).or(Some(COMPANY)), about: String::new(), starts: None, ends: None, pos: id, batch: None, sample }
}

struct Sim {
    book: Book,
    fresh: HashSet<Ref>,
}

fn simulate(base: &Book, d: &Value, rows: &[Row], active: &[bool], first: (i64, i64, i64)) -> Sim {
    let mut book = base.clone();
    let mut fresh = HashSet::new();
    // New orgs that a chosen row uses, with those above them. Only sample rows make a sample org.
    let made: Vec<Org> = new_orgs(d).iter().enumerate().map(|(n, o)| org_of_new(d, o, first.0 + n as i64, first.0, true)).collect();
    let mut used: HashMap<i64, bool> = HashMap::new();
    for row in rows.iter().zip(active).filter(|(_, on)| **on).map(|(r, _)| r) {
        let mut at = row.org;
        for _ in 0..=made.len() {
            let Some(o) = at.filter(|o| *o >= first.0).and_then(|o| made.get((o - first.0) as usize)) else { break };
            *used.entry(o.id).or_insert(true) &= row.sample;
            at = o.parent;
        }
    }
    for o in made {
        if let Some(sample) = used.get(&o.id) {
            fresh.insert(Ref::Org(o.id));
            book.orgs.push(Org { sample: *sample, ..o });
        }
    }
    let mut new = HashSet::new();
    let places: HashMap<i64, usize> = base.people.iter().enumerate().map(|(n, p)| (p.id, n)).collect();
    for row in rows.iter().zip(active).filter(|(_, on)| **on).map(|(r, _)| r) {
        match &row.work {
            Work::Hire(p) => book.people.push((**p).clone()),
            Work::Move(m) => {
                new.insert(m.id);
                book.moves.push((**m).clone());
            }
            Work::Info(info) => {
                if let Some(n) = match row.by { Ref::Hire(p) => places.get(&p), _ => None } {
                    edit::fill(&mut book.people[*n], info);
                }
            }
        }
        fresh.insert(row.by);
    }
    book.index();
    book.settle(&new);
    Sim { book, fresh }
}

/// The chosen rows that break a rule, and how.
fn broken(sim: &Sim, rows: &[Row], active: &[bool], first: (i64, i64, i64)) -> HashMap<usize, Vec<Problem>> {
    let mut out: HashMap<usize, Vec<Problem>> = HashMap::new();
    let problems = sim.book.check(&sim.fresh);
    if problems.is_empty() {
        return out;
    }
    let chosen = || rows.iter().enumerate().filter(|(n, _)| active[*n]);
    for p in problems {
        match p.by {
            // Every row that needs the org.
            Ref::Org(o) if o >= first.0 => {
                let inside = sim.book.under(o);
                chosen().filter(|(_, r)| r.org.is_some_and(|x| inside.contains(&x))).for_each(|(n, _)| out.entry(n).or_default().push(p.clone()));
            }
            by => chosen().filter(|(_, r)| r.by == by).for_each(|(n, _)| out.entry(n).or_default().push(p.clone())),
        }
    }
    out
}

// ---------- the list as the screen sees it ----------

fn title_of(say: &Say, d: &Value, j: &Judged, today: Day) -> String {
    // The first day of a staff list is when somebody joined, long ago.
    let list = if d["table"]["need_map"] == json!(true) { &d["table"]["before"] } else { &d["table"] };
    if list.is_object() {
        return say.t("draft.list_title", &[("date", day::long(&say.lang, today))]);
    }
    let first = j.rows.iter().filter(|r| r.on).filter_map(|r| r.date).min().unwrap_or(today);
    say.t("draft.default_title", &[("date", day::long(&say.lang, first))])
}

impl Judged {
    /// What the row changes, and which of it only follows from another org.
    fn diffs(&self, say: &Say, book: &Book, row: &Row, raw: &Value) -> Vec<(Diff, bool)> {
        let plain = |d: Vec<Diff>| d.into_iter().map(|d| (d, false)).collect::<Vec<_>>();
        match &row.work {
            Work::Hire(p) => plain(vec![say.hired(&self.view, &p.base)]),
            Work::Info(info) => plain(book.person(match row.by { Ref::Hire(p) => p, _ => 0 }).map(|p| {
                let mut now = p.clone();
                edit::fill(&mut now, info);
                edit::info_diffs(p, &now)
            }).unwrap_or_default()),
            Work::Move(m) if self.view.person(m.person).is_none() => {
                // Nobody to compare with: only what it will be.
                let to = |f, to: String| (Diff { f, from: String::new(), to }, false);
                let status = match m.kind {
                    Kind::Leave => say.status(&Status::Leave(m.leave.clone())),
                    Kind::Return => say.w("status.active"),
                    Kind::Exit => say.w("status.left"),
                    _ => String::new(),
                };
                let set = &m.set;
                let mut out = vec![to("status", status), to("org", say.org(&self.view, set.org.flatten()))];
                out.extend(set.lead.map(|l| to("lead", say.w(if l { "common.yes" } else { "common.no" }))));
                out.extend([("post", &set.post), ("rank", &set.rank), ("job", &set.job)].into_iter().filter_map(|(f, v)| Some(to(f, v.clone()?))));
                out.extend(set.work.as_ref().map(|w| to("work", say.work(w))));
                out.retain(|(d, _)| !d.to.is_empty());
                out
            }
            Work::Move(m) => {
                let mut m = self.sim.get(m.id).cloned().unwrap_or_else(|| (**m).clone());
                m.set.settle(&self.view.around(&m).0);
                say.diffs(&self.view, &m).into_iter().map(|d| { let auto = matches!(d.f, "lead" | "post") && raw["set"].get(d.f).is_none(); (d, auto) }).collect()
            }
        }
    }

    fn row(&self, say: &Say, book: &Book, today: Day, row: &Row, raw: &Value) -> Value {
        let status = match () {
            _ if row.same => "same",
            _ if !row.problems.is_empty() => "fix",
            _ if row.kind == "info" => "info",
            _ => "new",
        };
        let known = match row.who { Who::Known(p) => book.person(p), _ => None };
        let now = match (row.who, known) {
            (_, Some(p)) => Some(book.attrs(p, today)),
            (Who::Joins(j), _) => match &self.rows[j].work { Work::Hire(p) => Some(p.base.clone()), _ => None },
            _ => None,
        };
        let who = now.map(|a| [say.org(&self.view, a.org), if a.rank.is_empty() { a.post } else { a.rank }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "));
        let mut notes = vec![];
        if row.date.is_some_and(|d| d < today) && row.kind != "note" && !(row.kind == "hire" && raw["src"] == "table") {
            notes.push("past");
        }
        if row.kind == "hire" && !row.same {
            let mut others = book.people.iter().filter(|p| p.name == row.name).map(|p| book.status(p, today) == Status::Left);
            let left = others.clone().any(|left| left);
            if left {
                notes.push("rejoin");
            }
            if others.any(|left| !left) || self.rows.iter().any(|r| r.kind == "hire" && !r.same && r.id != row.id && r.name == row.name) {
                notes.push("same_name");
            }
        }
        let diffs: Vec<Value> = self.diffs(say, book, row, raw).iter().map(|(d, auto)| if *auto { with(d.json(), "auto", json!(true)) } else { d.json() }).collect();
        let said = Some(s(raw, "said")).filter(|x| !x.is_empty()).unwrap_or_else(|| s(raw, "name"));
        let default_work = row.kind == "hire" && raw["set"].get("work").is_none_or(|_| raw["flags"].as_array().is_some_and(|f| f.contains(&json!("default_work"))));
        json!({
            "id": row.id, "on": row.on, "status": status, "kind": row.kind, "said": said, "person": known.map(|p| p.id), "name": row.name, "who": who.unwrap_or_default(),
            "date": state::date(row.date), "set": raw["set"], "leave": raw["leave"], "until": day::read(&s(raw, "until")).map(day::write), "reason": raw["reason"],
            "title": raw["title"], "body": raw["body"], "labels": raw["labels"], "quote": raw["quote"], "info": raw["info"], "diffs": diffs, "default_work": default_work,
            "problems": self.problems(row), "candidates": row.candidates, "notes": notes,
        })
    }

    /// On the screen a row is to blame, not an id that is not there yet.
    fn problems(&self, row: &Row) -> Vec<Value> {
        let there = |p: &Problem| p.fix.is_some_and(|(who, _)| who < self.first.1);
        row.problems.iter().map(|p| Problem { fix: p.fix.filter(|_| there(p)), ..p.clone() }).map(|p| with(p.json(), "by", json!(row.id))).collect()
    }
}

/// Writes the list out, and drops what no row uses any more.
fn show(app: &App, book: &Book, d: &mut Value) -> Rpc {
    let (say, today) = (app.say(), day::today());
    // Without the table itself nobody can choose its columns any more.
    if d["table"]["need_map"] == json!(true) && lock(&app.table).as_ref().is_none_or(|h| d["table"]["id"] != json!(h.id)) {
        d["table"] = d["table"]["before"].clone();
    }
    prune(d, &HashSet::new());
    let j = judge(&say, book, d, today);
    // When the row before it changes, this one may be seen again, but not chosen.
    for (r, _) in rows_mut(d).iter_mut().zip(&j.rows).filter(|(_, row)| row.twice) {
        (r["on"], r["twin"]) = (json!(false), json!(true));
    }
    d["left"] = json!(j.rows.iter().filter(|r| !r.same).count());
    let raw = rows_of(d);
    let srcs: HashSet<&str> = raw.iter().filter_map(|r| r["src"].as_str()).collect();
    let source = match srcs.len() {
        0 => json!(null),
        1 => json!(srcs.iter().next()),
        _ => json!("mixed"),
    };
    let mut uses: HashMap<&str, usize> = HashMap::new();
    raw.iter().filter_map(|r| r["set"]["org"].as_str()).for_each(|k| *uses.entry(k).or_default() += 1);
    let made: Vec<Value> = new_orgs(d).iter().map(|o| json!({ "key": o["key"], "name": o["name"], "parent": o["parent"], "n": uses.get(o["key"].as_str().unwrap_or_default()).unwrap_or(&0) })).collect();
    let mut unknown: Vec<(String, usize)> = vec![];
    for (row, r) in j.rows.iter().zip(raw).filter(|(row, _)| row.problems.iter().any(|p| matches!(p.code, "org_unknown" | "org_many"))) {
        let said = s(r, "org_said");
        let said = if said.is_empty() { row.problems.iter().flat_map(|p| &p.vars).find(|(k, _)| *k == "org").map(|(_, v)| v.clone()).unwrap_or_default() } else { said };
        match unknown.iter_mut().find(|(x, _)| plain(x) == plain(&said)) {
            Some((_, n)) => *n += 1,
            None => unknown.push((said, 1)),
        }
    }
    let title = d["title"].as_str().map_or_else(|| title_of(&say, d, &j, today), String::from);
    Ok(json!({
        "n": raw.len(), "on": j.rows.iter().filter(|r| r.on).count(), "title": title, "note": d["note"], "sample": raw.iter().any(|r| r["sample"] == json!(true)),
        "source": source, "dropped": d["dropped"], "private": d["private"] == json!(true), "table": show_table(app, d), "new_orgs": made,
        "unknown_orgs": unknown.iter().map(|(said, n)| json!({ "said": said, "n": n })).collect::<Vec<_>>(),
        "rows": j.rows.iter().zip(raw).map(|(row, r)| j.row(&say, book, today, row, r)).collect::<Vec<_>>(),
    }))
}

fn show_table(app: &App, d: &Value) -> Value {
    let mut t = d["table"].clone();
    if !t.is_object() {
        return Value::Null;
    }
    let held = lock(&app.table);
    let held = held.as_ref().filter(|h| t["id"] == json!(h.id));
    for col in t["columns"].as_array_mut().into_iter().flatten() {
        // The values of the table itself are never saved, so there is none after a restart.
        let i = col["i"].as_u64().unwrap_or(0) as usize;
        let first = held.and_then(|h| h.table.rows.iter().filter_map(|r| r.get(i)).find(|v| !v.is_empty()));
        col["sample"] = json!(first.map(String::as_str).unwrap_or_default());
    }
    t.as_object_mut().map(|t| t.remove("before"));
    t["fields"] = json!(table::FIELDS);
    t["can_map"] = json!(held.is_some());
    t["past_note"] = json!(rows_of(d).iter().any(|r| r["t"] == t["id"] && r["kind"] == "hire"));
    t
}

/// Takes out new orgs that neither a row nor another new org needs, but for those to `keep`.
fn prune(d: &mut Value, keep: &HashSet<String>) {
    loop {
        let used: HashSet<String> = rows_of(d).iter().filter_map(|r| r["set"]["org"].as_str()).chain(new_orgs(d).iter().filter_map(|o| o["parent"].as_str())).map(String::from).collect();
        let Some(list) = d["new_orgs"].as_array_mut() else { return };
        let n = list.len();
        list.retain(|o| o["key"].as_str().is_some_and(|k| used.contains(k) || keep.contains(k)));
        if list.len() == n {
            return;
        }
    }
}

fn save(c: &Connection, d: &Value) -> Out<()> {
    let nothing = rows_of(d).is_empty() && d["table"]["need_map"] != json!(true);
    db::put_setting(c, "draft", &if nothing { emptied(d) } else { d.clone() })?;
    Ok(())
}

/// The numbers of the rows go on, so what is open on the screen never belongs to another row of the same id.
pub fn emptied(d: &Value) -> Value {
    with(blank(), "seq", d["seq"].clone())
}

/// Changes the saved list and shows it.
fn change(app: &App, work: impl FnOnce(&Book, &mut Value) -> Out<()>) -> Rpc {
    app.write(|c| {
        let book = app.book(c)?;
        let mut d = load(c)?;
        work(&book, &mut d)?;
        let out = show(app, &book, &mut d)?;
        save(c, &d)?;
        Ok(out)
    })
}

/// `append` unless it says `replace`.
fn start(d: &mut Value, mode: &str) {
    if mode == "replace" {
        *d = emptied(d);
    }
}

// ---------- reading ----------

pub fn input(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let text = args["text"].as_str().unwrap_or_default();
    // No bump: only the screen that is being typed in knows better.
    let value = if text.trim().is_empty() { Value::Null } else { json!({ "text": text, "date": day::read(&s(args, "date")).map(day::write) }) };
    db::put_setting(&c, "input", &value)?;
    Ok(json!({}))
}

/// A file dropped from outside. The app copied it into the data folder for this one reading.
pub fn file(app: &App, args: &Value) -> Rpc {
    let bad = |_| user("error.bad_file");
    let root = app.env().db.parent().map(std::path::Path::to_path_buf).unwrap_or_default().canonicalize().map_err(bad)?;
    let path = std::path::PathBuf::from(s(args, "path")).canonicalize().map_err(bad)?;
    let kind = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    if !path.starts_with(&root) || !["csv", "tsv", "txt"].contains(&kind.as_str()) {
        return Err(user("error.bad_file"));
    }
    let size = path.metadata().map_err(bad)?.len() as usize;
    let bytes = if size > table::BYTES_MAX { Err(too_big(size)) } else { std::fs::read(&path).map_err(bad) };
    let _ = std::fs::remove_file(&path);
    Ok(json!({ "data": base64::engine::general_purpose::STANDARD.encode(bytes?) }))
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let mode = s(args, "mode");
    let lang = app.env().lang;
    if lock(&app.reading).is_some() {
        return Err(user("error.busy"));
    }
    let (text, csv) = match args["file"].as_object() {
        Some(f) => {
            let name = f.get("name").and_then(Value::as_str).unwrap_or_default().to_lowercase();
            let csv = name.ends_with(".csv") || name.ends_with(".tsv");
            let data = f.get("data").and_then(Value::as_str).filter(|_| csv || name.ends_with(".txt")).ok_or(user("error.bad_file"))?;
            if data.len() > table::BYTES_MAX / 3 * 4 + 4 {
                return Err(too_big(data.len() / 4 * 3));
            }
            let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| user("error.bad_file"))?;
            (table::decode(&bytes, &lang), csv)
        }
        None => (args["text"].as_str().unwrap_or_default().to_string(), false),
    };
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    let c = app.db()?;
    let waiting = rows_of(&load(&c)?).len();
    if waiting > 0 && mode.is_empty() {
        return Ok(json!({ "waiting": waiting }));
    }
    if let Some(t) = table::split(&text, csv)? {
        return read_table(app, t, &mode);
    }
    if text.trim().chars().count() > TEXT_MAX {
        return Err(user("error.too_long"));
    }
    let book = app.book(&c)?;
    let base = day::read(&s(args, "date")).unwrap_or_else(day::today);
    let of_sample = sample::is_memo(&c, &book, &text)?;
    drop(c);
    read_text(app, book, text, base, mode, of_sample)
}

/// The model answers in its own thread: a closed screen does not lose what was read, and stopping does not wait for it.
fn read_text(app: &App, book: Book, text: String, base: Day, mode: String, of_sample: bool) -> Rpc {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let me = app.me.upgrade().ok_or(user("error.failed"))?;
    let (answer, wait) = channel();
    {
        let mut now = lock(&app.reading);
        if now.is_some() {
            return Err(user("error.busy"));
        }
        *now = Some(Reading { id, answer });
    }
    thread::spawn(move || {
        let found = catch_unwind(AssertUnwindSafe(|| reader::read(&me, &book, &text, base))).unwrap_or_else(|_| Err(user("error.ai_failed")));
        let mut now = lock(&me.reading);
        let Some(mine) = now.take_if(|r| r.id == id) else { return };
        let out = found.and_then(|r| {
            if r.rows.is_empty() {
                return Ok(json!({ "none": true, "dropped": r.dropped, "private": r.private }));
            }
            change(&me, |book, d| {
                start(d, &mode);
                d["dropped"] = json!(d["dropped"].as_u64().unwrap_or(0) + r.dropped as u64);
                d["private"] = json!(d["private"] == json!(true) || r.private);
                put(d, book, &r.rows, "text", None, of_sample)
            })
        });
        drop(now);
        let _ = mine.answer.send(out);
    });
    wait.recv().unwrap_or_else(|_| Err(user("error.failed")))
}

pub fn stop(app: &App) -> Rpc {
    if let Some(r) = lock(&app.reading).take() {
        let _ = r.answer.send(Ok(json!({ "stopped": true })));
    }
    Ok(json!({}))
}

fn read_table(app: &App, t: Table, mode: &str) -> Rpc {
    let today = day::today();
    let none = || Ok(json!({ "none": true, "dropped": 0, "private": false }));
    // A header with nothing under it.
    if t.rows.is_empty() {
        return none();
    }
    let id = day::now_ms() as u64;
    let was = lock(&app.table).clone();
    let out = change(app, |book, d| {
        // One that still waits for its columns gives way to this one.
        let waits = d["table"]["need_map"] == json!(true);
        let table = if waits { d["table"]["before"].clone() } else { d["table"].clone() };
        let before = if waits { was.clone().and_then(|h| h.before) } else { was.clone().map(Box::new) };
        let mut h = Held { id, table: t, apply: today, made: HashMap::new(), aside: None, before };
        d["table"] = json!({ "id": id, "replace": mode == "replace", "before": table });
        lay_table(d, book, &mut h, &app.env().lang, today, false)?;
        *lock(&app.table) = Some(h);
        Ok(())
    });
    if out.is_err() {
        // The old table keeps its rows.
        *lock(&app.table) = was;
    }
    out
}

/// Puts the rows of a table where its old ones were, with what a person did to those. Until its columns are known the list stays as it is.
fn lay_table(d: &mut Value, book: &Book, h: &mut Held, lang: &str, today: Day, mapped: bool) -> Out<()> {
    let has = |f: &str| h.table.columns.iter().any(|c| c.field == Some(f));
    let known = has("name") && h.table.columns.iter().filter(|c| c.field.is_some()).count() > 1;
    let rows = if known { table::rows(&h.table, book, lang, today, h.apply) } else { vec![] };
    let need_map = rows.is_empty();
    let columns: Vec<Value> = h.table.columns.iter().enumerate().map(|(i, c)| json!({ "i": i, "head": c.head, "field": c.field, "private": c.private })).collect();
    let unread: Vec<&str> = h.table.columns.iter().filter(|c| c.field.is_none()).map(|c| c.head.as_str()).collect();
    let (replace, before) = (d["table"]["replace"] == json!(true), d["table"]["before"].clone());
    if replace && !need_map {
        start(d, "replace");
    }
    d["table"] = json!({
        "id": h.id, "columns": columns, "apply": day::write(h.apply), "unread": unread, "need_map": need_map,
        "replace": replace && need_map, "before": if need_map { before } else { Value::Null },
    });
    let place = rows_of(d).iter().position(|r| r["t"] == json!(h.id)).unwrap_or(rows_of(d).len());
    let (mine, rest): (Vec<Value>, Vec<Value>) = rows_mut(d).split_off(place).into_iter().partition(|r| r["t"] == json!(h.id));
    if need_map {
        h.aside = h.aside.take().or(Some(mine).filter(|l| !l.is_empty()));
        rows_mut(d).extend(rest);
        return Ok(());
    }
    h.before = None;
    let old = h.aside.take().unwrap_or(mine);
    if mapped {
        // Other columns may hang the new orgs elsewhere. Only what somebody chose or renamed stays.
        let chosen = old.iter().filter(|r| h.made.get(&r["at"].to_string()).is_none_or(|was| r["set"]["org"] != was["set"]["org"]));
        let named = new_orgs(d).iter().filter(|o| o["name"] != o["as"] || o["parent"] != o["up"]).map(|o| &o["key"]);
        let keep = chosen.chain(&rest).map(|r| &r["set"]["org"]).chain(named).filter_map(Value::as_str).map(String::from).collect();
        prune(d, &keep);
    }
    put(d, book, &rows, "table", Some(h.id), false)?;
    let fresh = rows_mut(d).split_off(place);
    let made = fresh.iter().map(|r| (r["at"].to_string(), r.clone())).collect();
    let rows = if h.made.is_empty() { fresh } else { corrected(book, h, fresh, old) };
    h.made = made;
    rows_mut(d).extend(rows.into_iter().chain(rest));
    Ok(())
}

/// The rows made anew, with everything a person did to the old ones.
fn corrected(book: &Book, h: &Held, fresh: Vec<Value>, old: Vec<Value>) -> Vec<Value> {
    let mut old: HashMap<String, Value> = old.into_iter().map(|r| (r["at"].to_string(), r)).collect();
    let mut out = vec![];
    for mut row in fresh {
        let at = row["at"].to_string();
        match (old.remove(&at), h.made.get(&at)) {
            (Some(mine), Some(was)) => {
                for k in PARTS.into_iter().filter(|k| mine[*k] != was[*k]) {
                    row[k] = mine[k].clone();
                }
                for part in ["set", "info"] {
                    let keys: HashSet<&String> = [&mine, was].into_iter().filter_map(|r| r[part].as_object()).flat_map(Map::keys).collect();
                    for k in keys.into_iter().filter(|k| mine[part].get(k) != was[part].get(k)) {
                        match mine[part].get(k) {
                            Some(v) => row[part][k] = v.clone(),
                            None => _ = row[part].as_object_mut().and_then(|m| m.remove(k)),
                        }
                    }
                }
                row["id"] = mine["id"].clone();
                out.push(row);
            }
            // Taken out by the person.
            (None, Some(_)) => {}
            _ => out.push(row),
        }
    }
    // The line says nothing new by now, but the person wrote something there.
    for (at, mut mine) in old {
        let Some(was) = h.made.get(&at) else { continue };
        let same = |k: &str| mine[k] == was[k];
        if PARTS[2..].iter().all(|k| same(k)) && same("set") && same("info") {
            continue;
        }
        if mine["kind"] == "change" && mine["date"] == was["date"] {
            let joined = mine["person"].as_i64().and_then(|p| book.person(p)).map_or(h.apply, |p| p.joined);
            mine["date"] = json!(day::write(h.apply.max(joined)));
        }
        out.retain(|r| r["at"][0] != mine["at"][0] || r["same"] != json!(true));
        out.push(mine);
    }
    out.sort_by_key(|r| (r["at"][0].as_u64(), r["at"][1].as_u64()));
    out
}

pub fn map(app: &App, args: &Value) -> Rpc {
    let (today, lang) = (day::today(), app.env().lang);
    let was = lock(&app.table).clone();
    let out = change(app, |book, d| {
        let mut h = was.clone().filter(|h| d["table"]["id"] == json!(h.id)).ok_or(user("error.gone"))?;
        let columns = h.table.columns.clone();
        for (i, f) in args["map"].as_object().into_iter().flatten() {
            let Some(i) = i.parse::<usize>().ok().filter(|i| h.table.columns.get(*i).is_some_and(|c| !c.private)) else { continue };
            let field = f.as_str().and_then(table::field);
            if field.is_some() {
                h.table.columns.iter_mut().filter(|c| c.field == field).for_each(|c| c.field = None);
            }
            h.table.columns[i].field = field;
        }
        h.apply = day::read(&s(args, "apply")).unwrap_or(h.apply);
        let mapped = h.table.columns != columns;
        lay_table(d, book, &mut h, &lang, today, mapped)?;
        *lock(&app.table) = Some(h);
        Ok(())
    });
    if out.is_err() {
        *lock(&app.table) = was;
    }
    out
}

/// Gives up a table that waits for its columns. The list is as it was before it.
pub fn unmap(app: &App) -> Rpc {
    let was = lock(&app.table).clone();
    let out = change(app, |_, d| {
        let h = was.clone().filter(|h| d["table"]["id"] == json!(h.id) && d["table"]["need_map"] == json!(true)).ok_or(user("error.gone"))?;
        d["table"] = d["table"]["before"].clone();
        *lock(&app.table) = h.before.map(|h| *h);
        Ok(())
    });
    if out.is_err() {
        *lock(&app.table) = was;
    }
    out
}

// ---------- correcting ----------

pub fn get(app: &App) -> Rpc {
    let c = app.db()?;
    let book = app.book(&c)?;
    show(app, &book, &mut load(&c)?)
}

pub fn add(app: &App, args: &Value) -> Rpc {
    let rows = args["rows"].as_array().cloned().unwrap_or_default();
    change(app, |book, d| {
        start(d, &s(args, "mode"));
        if let Some(t) = args["title"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
            d["title"] = json!(t);
        }
        put(d, book, &rows, "hand", None, false)
    })
}

fn wanted(ids: &Value) -> Option<HashSet<String>> {
    ids.as_array().map(|l| l.iter().filter_map(Value::as_str).map(String::from).collect())
}

fn unflag(row: &mut Value, flags: &[&str]) {
    if let Some(l) = row["flags"].as_array_mut() {
        l.retain(|f| !flags.iter().any(|x| f == x));
    }
}

fn link(row: &mut Value, person: &Value) {
    row["person"] = person.clone();
    row["candidates"] = json!([]);
    unflag(row, &["who_check", "who_many"]);
}

pub fn row(app: &App, args: &Value) -> Rpc {
    let (id, patch) = (s(args, "id"), &args["patch"]);
    change(app, |_, d| {
        name_org(d, &patch["set"]["org"]);
        let row = rows_mut(d).iter_mut().find(|r| r["id"] == json!(id)).ok_or(user("error.gone"))?;
        if patch.get("name").is_some() {
            link(row, &Value::Null);
            row["said"] = json!(s(patch, "name"));
        }
        for k in ["kind", "name", "date", "leave", "until", "reason", "title", "body", "quote"] {
            if patch.get(k).is_some() {
                row[k] = json!(s(patch, k));
            }
        }
        if patch.get("date").is_some() {
            row["date_said"] = json!("");
        }
        if patch["kind"] == "hire" {
            link(row, &Value::Null);
        }
        if !patch["person"].is_null() {
            link(row, &patch["person"]);
        }
        if patch.get("labels").is_some() {
            row["labels"] = json!(labels(&patch["labels"]));
        }
        if let Some(on) = patch["on"].as_bool() {
            row["on"] = json!(on);
        }
        lay(row, patch);
        if patch["set"].get("org").is_some() {
            row["org_said"] = json!("");
        }
        if patch["set"].get("work").is_some() {
            unflag(row, &["default_work"]);
        }
        for k in patch["unset"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            row["set"].as_object_mut().and_then(|m| m.remove(k));
            if k == "org" {
                row["org_said"] = json!("");
            }
        }
        Ok(())
    })
}

pub fn rows(app: &App, args: &Value) -> Rpc {
    let (ids, on) = (wanted(&args["ids"]), args["on"].as_bool().unwrap_or(true));
    let say = app.say();
    change(app, |book, d| {
        // A row to correct keeps its choice, so it is chosen once it is right.
        let ids = ids.unwrap_or_else(|| judge(&say, book, d, day::today()).rows.iter().filter(|r| r.problems.is_empty()).map(|r| r.id.clone()).collect());
        rows_mut(d).iter_mut().filter(|r| ids.contains(r["id"].as_str().unwrap_or_default())).for_each(|r| r["on"] = json!(on));
        Ok(())
    })
}

pub fn remove(app: &App, args: &Value) -> Rpc {
    let ids = wanted(&args["ids"]).ok_or(user("error.need"))?;
    change(app, |_, d| {
        rows_mut(d).retain(|r| !ids.contains(r["id"].as_str().unwrap_or_default()));
        Ok(())
    })
}

pub fn clear(app: &App) -> Rpc {
    *lock(&app.table) = None;
    change(app, |_, d| {
        start(d, "replace");
        Ok(())
    })
}

pub fn head(app: &App, args: &Value) -> Rpc {
    let more = labels(&args["labels"]);
    change(app, |_, d| {
        if args.get("title").is_some() {
            d["title"] = json!(Some(s(args, "title")).filter(|t| !t.is_empty()));
        }
        if args.get("note").is_some() {
            d["note"] = json!(s(args, "note"));
        }
        rows_mut(d).iter_mut().for_each(|r| add_labels(r, &more));
        Ok(())
    })
}

fn add_labels(row: &mut Value, more: &[String]) {
    let mut all = labels(&row["labels"]);
    all.extend(more.iter().cloned());
    row["labels"] = json!(labels(&json!(all)));
}

fn said(row: &Value) -> String {
    called(&Some(s(row, "said")).filter(|x| !x.is_empty()).unwrap_or_else(|| s(row, "name")))
}

pub fn who(app: &App, args: &Value) -> Rpc {
    change(app, |book, d| {
        if args["sure"] == json!(true) {
            let row = rows_mut(d).iter_mut().find(|r| r["id"] == args["id"]).ok_or(user("error.gone"))?;
            unflag(row, &["who_check"]);
            return Ok(());
        }
        let want = called(&s(args, "said"));
        if want.is_empty() {
            return Err(user("error.need"));
        }
        let mut mine: Vec<&mut Value> = rows_mut(d).iter_mut().filter(|r| r["kind"] != "hire" && said(r) == want).collect();
        if mine.is_empty() {
            return Err(user("error.gone"));
        }
        if args["hire"] == json!(true) {
            // One row becomes the joining. The others are about the person who joins by it.
            for r in &mut mine {
                link(r, &Value::Null);
            }
            let n = (0..mine.len()).min_by_key(|n| (mine[*n]["kind"] != "change", s(mine[*n], "date"), *n)).unwrap_or(0);
            let name = Some(s(mine[n], "said")).filter(|x| !x.is_empty()).unwrap_or_else(|| s(mine[n], "name"));
            (mine[n]["kind"], mine[n]["name"]) = (json!("hire"), json!(name));
            return Ok(());
        }
        if args["person"].as_i64().is_some_and(|p| book.person(p).is_none()) || args["person"].is_null() {
            return Err(user("error.gone"));
        }
        mine.into_iter().for_each(|r| link(r, &args["person"]));
        Ok(())
    })
}

pub fn org(app: &App, args: &Value) -> Rpc {
    let want = plain(&s(args, "said"));
    if want.is_empty() && args["make"] == json!(true) {
        return Err(user("error.need"));
    }
    change(app, |book, d| {
        let to = if args["make"] == json!(true) {
            let parent = if args["parent"].is_null() { json!(COMPANY) } else { args["parent"].clone() };
            make_org(d, &s(args, "said"), parent)
        } else {
            args["use"].clone()
        };
        if to.as_i64().is_some_and(|o| book.org(o).is_none()) || to.is_null() {
            return Err(user("error.gone"));
        }
        // A saved org that was deleted since has no name to go by.
        let lost = |r: &Value| r["set"]["org"].as_i64().is_some_and(|o| book.org(o).is_none());
        for r in rows_mut(d).iter_mut().filter(|r| if want.is_empty() { lost(r) } else { plain(&s(r, "org_said")) == want }) {
            r["set"]["org"] = to.clone();
            r["org_said"] = json!("");
        }
        Ok(())
    })
}

pub fn new_org(app: &App, args: &Value) -> Rpc {
    let key = args["key"].clone();
    change(app, |_, d| {
        let old = new_org_at(d, &key).ok_or(user("error.gone"))?.clone();
        if args["drop"] == json!(true) {
            for r in rows_mut(d).iter_mut().filter(|r| r["set"]["org"] == key) {
                r["org_said"] = old["name"].clone();
                r["set"].as_object_mut().and_then(|m| m.remove("org"));
            }
            for o in d["new_orgs"].as_array_mut().into_iter().flatten().filter(|o| o["parent"] == key) {
                o["parent"] = old["parent"].clone();
            }
            d["new_orgs"].as_array_mut().into_iter().for_each(|l| l.retain(|o| o["key"] != key));
            return Ok(());
        }
        let name = s(args, "name");
        for o in d["new_orgs"].as_array_mut().into_iter().flatten().filter(|o| o["key"] == key) {
            if !name.is_empty() {
                o["name"] = json!(name);
            }
            if !args["parent"].is_null() {
                o["parent"] = args["parent"].clone();
            }
        }
        Ok(())
    })
}

// ---------- registering ----------

struct Saved {
    orgs: HashMap<String, i64>,
    people: HashMap<String, i64>,
    counts: Value,
}

/// Saves every chosen row as one batch, or nothing. `Err` holds the problems.
fn store(app: &App, c: &Connection, book: &Book, j: &Judged, title: &str, note: &str, today: Day) -> Out<Result<Saved, Vec<Value>>> {
    let heading = edit::heading(title, note);
    if !heading.is_empty() {
        return Ok(Err(heading));
    }
    let on = || j.rows.iter().filter(|r| r.on);
    let batch = edit::put_batch(c, title, note, day::now_ms(), on().all(|r| r.sample))?;
    let (mut orgs, mut people) = (HashMap::new(), HashMap::new());
    let mut whose: HashMap<Ref, &str> = HashMap::new();
    let real = |orgs: &HashMap<i64, i64>, o: i64| orgs.get(&o).copied().unwrap_or(o);
    let mut places: HashMap<i64, i64> = HashMap::new();
    for o in state::top_down(&j.sim).into_iter().filter(|o| o.id >= j.first.0) {
        let parent = o.parent.map(|p| real(&orgs, p));
        let next = places.entry(parent.unwrap_or(COMPANY)).or_insert_with(|| parent.map_or(0, |p| book.children(p).map(|x| x.pos + 1).max().unwrap_or(0)));
        orgs.insert(o.id, edit::put_org(c, &Org { parent, pos: *next, batch: Some(batch), ..o.clone() })?);
        *next += 1;
    }
    let settings = state::settings(c)?;
    let mut numbers = Numbers::new(&settings.prefix, j.sim.people.iter().filter_map(|p| p.number.clone()));
    let mut hires: Vec<Person> = j.sim.people.iter().filter(|p| p.id >= j.first.1).cloned().collect();
    let mut order: Vec<usize> = (0..hires.len()).collect();
    order.sort_by_key(|n| (hires[*n].joined, *n));
    let mut unnumbered = 0;
    for n in order.into_iter().filter(|_| settings.auto) {
        if hires[n].number.is_none() {
            hires[n].number = numbers.give(hires[n].joined);
            unnumbered += usize::from(hires[n].number.is_none());
        }
    }
    // Numbers that people give up have to be free before someone new gets one.
    let mut info = vec![];
    let mut known: Vec<&Person> = vec![];
    for row in on().filter(|r| r.kind == "info") {
        let Ref::Hire(id) = row.by else { continue };
        let (Some(a), Some(b)) = (book.person(id), j.sim.person(id)) else { continue };
        if known.iter().all(|p| p.id != id) {
            let (before, after) = (edit::info_of(a), edit::info_of(b));
            let differs = |v: &Value, w: &Value| -> Value { v.as_object().into_iter().flatten().filter(|(k, x)| w[k.as_str()] != **x).map(|(k, x)| (k.clone(), x.clone())).collect::<Map<_, _>>().into() };
            info.push(json!({ "person": id, "before": differs(&before, &after), "after": differs(&after, &before) }));
            known.push(b);
            whose.insert(row.by, &row.id);
        }
    }
    edit::save_people(c, &known)?;
    for p in &mut hires {
        p.base.org = p.base.org.map(|o| real(&orgs, o));
        p.batch = Some(batch);
        people.insert(p.id, edit::put_person(c, p)?);
    }
    let mut moves = HashMap::new();
    for m in j.sim.moves.iter().filter(|m| m.id >= j.first.2) {
        let mut m = m.clone();
        (m.batch, m.person) = (batch, people.get(&m.person).copied().unwrap_or(m.person));
        m.set.org = m.set.org.map(|o| o.map(|o| real(&orgs, o)));
        moves.insert(m.id, edit::put_move(c, &m)?);
    }
    for row in on() {
        match row.by {
            Ref::Hire(p) if row.kind == "hire" => _ = people.get(&p).map(|p| whose.insert(Ref::Hire(*p), &row.id)),
            Ref::Move(m) => _ = moves.get(&m).map(|m| whose.insert(Ref::Move(*m), &row.id)),
            _ => {}
        }
    }
    c.execute("UPDATE batches SET info = ?2 WHERE id = ?1", (batch, Value::from(info.clone()).to_string()))?;
    let fresh: HashSet<Ref> = whose.keys().copied().chain(orgs.values().map(|o| Ref::Org(*o))).collect();
    let problems = app.book(c)?.check(&fresh);
    if !problems.is_empty() {
        return Ok(Err(problems.iter().map(|p| with(p.json(), "by", whose.get(&p.by).map_or_else(|| json!(p.by.id()), |id| json!(id)))).collect()));
    }
    let dated = || on().filter_map(|r| Some((r.kind.as_str(), r.date?)));
    let planned = dated().filter(|(_, d)| *d > today).count();
    // The chart shows an exit on the day after.
    let first = dated().filter(|(_, d)| *d > today).map(|(k, d)| if k == "exit" { day::plus(d, 1) } else { d }).min();
    let counts = json!({
        "ok": true, "batch": batch, "today": dated().count() - planned, "planned": planned, "info": info.len(), "first": state::date(first),
        "sample": on().all(|r| r.sample), "unnumbered": unnumbered,
    });
    let key = |id: &i64| j.keys.get(id).and_then(Value::as_str).map(String::from);
    let people = on().filter(|r| r.kind == "hire").filter_map(|r| Some((r.id.clone(), *people.get(&match r.by { Ref::Hire(p) => p, _ => return None })?))).collect();
    Ok(Ok(Saved { orgs: orgs.iter().filter_map(|(k, v)| Some((key(k)?, *v))).collect(), people, counts }))
}

pub fn commit(app: &App) -> Rpc {
    let (say, today) = (app.say(), day::today());
    let mut waits = false;
    let out = app.write(|c| {
        let book = app.book(c)?;
        let mut d = load(c)?;
        let j = judge(&say, &book, &d, today);
        if !j.rows.iter().any(|r| r.on) {
            return Err(user("error.none_on"));
        }
        let title = d["title"].as_str().map_or_else(|| title_of(&say, &d, &j, today), String::from);
        let saved = match store(app, c, &book, &j, &title, &s(&d, "note"), today)? {
            Ok(saved) => saved,
            Err(problems) => return Ok(json!({ "ok": false, "problems": problems })),
        };
        // What was not chosen stays, and now knows the people and orgs that are there.
        let stays: HashSet<&str> = j.rows.iter().filter(|r| !r.on && !r.same).map(|r| r.id.as_str()).collect();
        rows_mut(&mut d).retain(|r| stays.contains(r["id"].as_str().unwrap_or_default()));
        for r in rows_mut(&mut d) {
            r["t"] = Value::Null;
            if let Some(p) = r["person"].as_str().and_then(|p| saved.people.get(p)) {
                r["person"] = json!(p);
            }
            if let Some(o) = r["set"]["org"].as_str().and_then(|o| saved.orgs.get(o)) {
                r["set"]["org"] = json!(o);
            }
        }
        if let Some(list) = d["new_orgs"].as_array_mut() {
            list.retain(|o| !saved.orgs.contains_key(o["key"].as_str().unwrap_or_default()));
            for o in list {
                for k in ["parent", "up"] {
                    if let Some(up) = o[k].as_str().and_then(|p| saved.orgs.get(p)) {
                        o[k] = json!(up);
                    }
                }
            }
        }
        (d["title"], d["note"], d["dropped"], d["private"]) = (Value::Null, json!(""), json!(0), json!(false));
        // A table that still waits for its columns has nothing in this batch.
        waits = d["table"]["need_map"] == json!(true);
        if waits {
            (d["table"]["before"], d["table"]["replace"]) = (Value::Null, json!(false));
        } else {
            d["table"] = Value::Null;
        }
        let book = app.book(c)?;
        show(app, &book, &mut d)?;
        save(c, &d)?;
        Ok(saved.counts)
    })?;
    if out["ok"] == json!(true) {
        let mut held = lock(&app.table);
        *held = held.take().filter(|_| waits).map(|h| Held { before: None, ..h });
    }
    Ok(out)
}

/// The same rows and the same rules without the saved list, for the tools. Here one wrong row holds all of them back.
pub fn register(app: &App, args: &Value) -> Rpc {
    let (say, today) = (app.say(), day::today());
    let rows = args["rows"].as_array().filter(|r| !r.is_empty()).ok_or(user("error.none_on"))?;
    let all = labels(&args["labels"]);
    app.change(args["dry"] == json!(true), |c| {
        let book = app.book(c)?;
        let mut d = blank();
        put(&mut d, &book, rows, "hand", None, false)?;
        for r in rows_mut(&mut d) {
            r["on"] = json!(true);
            add_labels(r, &all);
        }
        let j = judge(&say, &book, &d, today);
        let mut problems = vec![];
        for (n, row) in j.rows.iter().enumerate() {
            problems.extend(j.problems(row).into_iter().map(|p| with(p, "row", json!(n))));
            if row.same {
                problems.push(json!({ "code": "no_change", "by": row.id, "vars": {}, "fix": null, "row": n }));
            }
        }
        if !problems.is_empty() {
            return Ok(json!({ "ok": false, "problems": problems }));
        }
        let title = Some(s(args, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| title_of(&say, &d, &j, today));
        let place = |p: &Value| j.rows.iter().position(|r| p["by"] == json!(r.id));
        let saved = match store(app, c, &book, &j, &title, &s(args, "note"), today)? {
            Ok(saved) => saved,
            Err(problems) => return Ok(json!({ "ok": false, "problems": problems.into_iter().map(|p| { let n = place(&p); with(p, "row", json!(n)) }).collect::<Vec<_>>() })),
        };
        let shown: Vec<Value> = j.rows.iter().zip(rows_of(&d)).map(|(row, raw)| {
            let diffs: Vec<Value> = j.diffs(&say, &book, row, raw).iter().map(|(d, _)| d.json()).collect();
            json!({ "name": row.name, "kind": row.kind, "date": state::date(row.date), "diffs": diffs })
        }).collect();
        Ok(with(saved.counts, "rows", json!(shown)))
    })
}
