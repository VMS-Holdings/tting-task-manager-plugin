//! Courses and their units: what is open, how far the person got, readings and steps, and the end of a course.
use crate::app::Cx;
use crate::calc::{self, num};
use crate::catalog::{self, Course};
use crate::db::{self, all, one};
use crate::rpc::{Out, Rpc, lock, s, user};
use crate::{helper, jobs, made, task, test};
use serde_json::{Value, json};
use std::collections::HashMap;

pub struct UnitInfo {
    pub key: String,
    pub kind: String,
    pub group: String,
    pub title: String,
    pub status: String,
    pub score: Option<f64>,
    pub open: bool,
    /// Counts for the end of the course.
    pub need: bool,
    /// Of a unit that the model writes: ready, making or failed.
    pub state: Option<&'static str>,
}

/// A course as the screens and the tools see it.
pub struct Info {
    pub key: String,
    pub made: bool,
    pub cat: String,
    pub art: String,
    pub shape: usize,
    pub title: String,
    pub about: String,
    pub find: String,
    pub person: String,
    pub minutes: i64,
    pub at: i64,
    pub units: Vec<UnitInfo>,
    pub enrolled_at: Option<i64>,
    pub fav: bool,
    pub seq: bool,
    pub last: Option<String>,
    pub status: &'static str,
    pub progress: f64,
    pub score: Option<f64>,
    pub sample: bool,
    pub busy: bool,
}

#[derive(Clone)]
pub struct Row {
    pub status: String,
    pub score: Option<f64>,
}

struct Kept {
    at: i64,
    fav: bool,
    seq: bool,
    last: Option<String>,
    left: bool,
    sample: bool,
}

pub fn rows(x: &Cx, course: &str) -> Out<HashMap<String, Row>> {
    let row = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, Row { status: r.get(1)?, score: r.get(2)? }));
    Ok(all(x.c, "SELECT unit, status, score FROM units WHERE course = ?1", [course], row)?.into_iter().collect())
}

fn kept(x: &Cx, course: &str) -> Out<Option<Kept>> {
    let row = |r: &rusqlite::Row<'_>| Ok(Kept { at: r.get(0)?, fav: r.get(1)?, seq: r.get(2)?, last: r.get(3)?, left: r.get::<_, Option<i64>>(4)?.is_some(), sample: r.get(5)? });
    Ok(one(x.c, "SELECT at, fav, seq, last_unit, left_at, sample FROM enrolled WHERE course = ?1", [course], row)?)
}

pub fn keys(x: &Cx) -> Out<Vec<String>> {
    let mut keys: Vec<String> = catalog::all().iter().map(|c| c.key.clone()).collect();
    keys.extend(made::ids(x)?.into_iter().map(|id| format!("m{id}")));
    Ok(keys)
}

pub fn info(x: &Cx, key: &str) -> Out<Info> {
    let rows = rows(x, key)?;
    let mut info = match catalog::get(key) {
        Some(c) => basic(x, c),
        None => made::info(x, key, &rows)?,
    };
    for u in &mut info.units {
        if let Some(row) = rows.get(&u.key) {
            u.status = row.status.clone();
            u.score = row.score;
        }
    }
    if let Some(k) = kept(x, key)? {
        info.seq = k.seq;
        info.last = k.last;
        if !k.left {
            (info.enrolled_at, info.fav, info.sample) = (Some(k.at), k.fav, k.sample);
        }
    }
    let need: Vec<&str> = info.units.iter().filter(|u| u.need).map(|u| u.status.as_str()).collect();
    let done = need.iter().filter(|s| **s == "done").count();
    info.status = calc::course_status(&need);
    info.progress = calc::share(done, need.len());
    if info.made {
        // A chapter that is only open is a course begun, even when no chapter is read to its end.
        if info.status == "none" && info.units.iter().any(|u| u.status != "none") {
            info.status = "doing";
        }
    } else {
        info.score = calc::mean(&info.units.iter().filter(|u| u.need).filter_map(|u| u.score).collect::<Vec<_>>());
        if info.seq {
            let mut before = true;
            for u in &mut info.units {
                u.open = before || u.status == "done";
                before = before && u.status == "done";
            }
        }
    }
    Ok(info)
}

fn basic(x: &Cx, c: &Course) -> Info {
    let t = |k: &str| x.t(&format!("course.{}.{k}", c.key));
    let unit = |u: &catalog::Unit| UnitInfo {
        key: u.key.clone(),
        kind: u.kind.clone(),
        group: u.group.clone(),
        title: t(&format!("{}.title", u.key)),
        status: "none".into(),
        score: None,
        open: true,
        need: true,
        state: None,
    };
    Info {
        key: c.key.clone(),
        made: false,
        cat: c.cat.clone(),
        art: c.art.clone(),
        shape: c.shape,
        title: t("title"),
        about: t("about"),
        find: t("find"),
        person: String::new(),
        minutes: c.minutes,
        at: 0,
        units: c.units.iter().map(unit).collect(),
        enrolled_at: None,
        fav: false,
        seq: false,
        last: None,
        status: "none",
        progress: 0.0,
        score: None,
        sample: false,
        busy: false,
    }
}

impl Info {
    pub fn json(&self, x: &Cx) -> Value {
        let mut groups: Vec<&str> = vec![];
        if !self.made {
            groups.extend(self.units.iter().map(|u| u.group.as_str()));
            groups.dedup();
        }
        let groups: Vec<Value> = groups.iter().map(|g| json!({ "key": g, "title": x.t(&format!("learn.group.{g}")) })).collect();
        let unit = |u: &UnitInfo| {
            let mut v = json!({ "key": u.key, "kind": u.kind, "group": u.group, "title": u.title, "status": u.status, "score": u.score.map(num), "open": u.open, "need": u.need });
            if let Some(state) = u.state {
                v["state"] = json!(state);
            }
            v
        };
        json!({ "key": self.key, "made": self.made, "cat": self.cat, "art": self.art, "shape": self.shape, "title": self.title, "about": self.about, "find": self.find, "person": self.person, "minutes": self.minutes, "at": self.at,
            "groups": groups, "units": self.units.iter().map(unit).collect::<Vec<_>>(), "enrolled": self.enrolled_at.is_some(), "enrolled_at": self.enrolled_at, "fav": self.fav, "seq": self.seq,
            "last": self.last, "status": self.status, "progress": num(self.progress), "score": self.score.map(num), "sample": self.sample, "busy": self.busy })
    }

    /// Whether every word looked for is in the names and the introduction, or among the words people look for (`find`). Spaces do not matter.
    pub fn fits(&self, x: &Cx, words: &str) -> bool {
        let all = [&self.title, &self.about, &self.find, &x.t(&format!("cat.{}", self.cat))].into_iter().chain(self.units.iter().map(|u| &u.title)).cloned().collect::<Vec<_>>().join("\n");
        let close = |s: &str| s.to_lowercase().split([' ', '\t']).collect::<String>();
        let all = close(&all);
        words.split_whitespace().all(|w| all.contains(&w.to_lowercase())) || all.contains(&close(words))
    }

    pub fn unit(&self, key: &str) -> Out<&UnitInfo> {
        self.units.iter().find(|u| u.key == key).ok_or_else(|| user("error.gone"))
    }
}

/// The course and the unit a call names. Both have to be there.
pub fn here(x: &Cx, a: &Value) -> Out<(Info, String)> {
    let info = info(x, &s(a, "course"))?;
    let unit = info.unit(&s(a, "unit"))?.key.clone();
    Ok((info, unit))
}

pub fn set_unit(x: &Cx, course: &str, unit: &str, status: &str, score: Option<f64>, sample: bool) -> Out<()> {
    let done_at = (status == "done").then_some(x.now);
    x.c.execute(
        "INSERT INTO units (course, unit, status, done_at, score, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (course, unit) DO UPDATE SET status = excluded.status, score = excluded.score, sample = excluded.sample,
           done_at = CASE WHEN excluded.status = 'done' THEN coalesce(units.done_at, excluded.done_at) END",
        (course, unit, status, done_at, score, sample),
    )?;
    Ok(())
}

/// Puts a course among the person's own. One they took out comes back with what they did in it.
pub fn join(x: &Cx, course: &str) -> Out<()> {
    x.c.execute(
        "INSERT INTO enrolled (course, at) VALUES (?1, ?2)
         ON CONFLICT (course) DO UPDATE SET at = excluded.at, left_at = NULL, sample = 0 WHERE left_at IS NOT NULL",
        (course, x.now),
    )?;
    Ok(())
}

// ---------- reading ----------
fn sample_in(x: &Cx) -> Out<bool> {
    crate::sample::count(x).map(|n| n > 0)
}

/// `widget`: a card on the desktop asks. The person is not looking at a course there.
pub fn state(x: &Cx, a: &Value) -> Rpc {
    if a["widget"] != true {
        lock(&x.app.seen).state = x.now;
    }
    let courses = keys(x)?.iter().map(|k| Ok(info(x, k)?.json(x))).collect::<Out<Vec<Value>>>()?;
    let ui = db::setting(x.c, "ui")?;
    Ok(json!({ "rev": db::rev(x.c)?, "lang": x.env.lang, "now": x.now, "courses": courses, "sample": sample_in(x)?,
        "first": db::count(x.c, "SELECT count(*) FROM subs WHERE sample = 0", [])? == 0, "sessions": crate::practice::total(x, None)?, "ui": if ui.is_object() { ui } else { json!({}) } }))
}

pub fn rev(x: &Cx, a: &Value) -> Rpc {
    if a["widget"] != true {
        lock(&x.app.seen).asked = x.now;
    }
    Ok(json!({ "rev": db::rev(x.c)?, "busy": jobs::any_running(x, "")? }))
}

pub fn unit(x: &Cx, a: &Value) -> Rpc {
    let (info, key) = here(x, a)?;
    {
        let mut seen = lock(&x.app.seen);
        (seen.course, seen.unit) = (info.key.clone(), x.now);
    }
    let kind = info.unit(&key)?.kind.clone();
    let mut out = json!({ "rev": db::rev(x.c)?, "course": info.json(x), "now": x.now, "kind": kind });
    let more = match kind.as_str() {
        "read" => reading(x, &info.key, &key)?,
        "steps" => steps(x, &info.key, &key),
        "task" => task::view(x, &info, &key)?,
        "test" => test::view(x, &info.key, &key)?,
        "chapter" => made::chapter(x, &info, &key)?,
        _ => made::quiz(x, &info)?,
    };
    for (k, v) in more.as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    Ok(out)
}

fn picked(x: &Cx, course: &str, unit: &str) -> Out<Value> {
    let kept: Option<Option<String>> = one(x.c, "SELECT picked FROM units WHERE course = ?1 AND unit = ?2", (course, unit), |r| r.get(0))?;
    Ok(kept.flatten().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or(Value::Null))
}

fn reading(x: &Cx, course: &str, unit: &str) -> Rpc {
    let at = format!("course.{course}.{unit}");
    let paras: Vec<String> = (1..=3).filter_map(|n| x.maybe(&format!("{at}.p{n}"))).collect();
    let check = match catalog::ask(x, &format!("{at}.check")) {
        Some(q) => {
            let mine = picked(x, course, unit)?;
            let options: Vec<Value> = catalog::order_of(&at).iter().enumerate().map(|(i, o)| json!({ "id": (i + 1).to_string(), "text": q.options[*o] })).collect();
            json!({ "ask": q.ask, "options": options, "done": mine["ok"] == true, "picked": mine["pick"], "ok": mine["ok"], "why": if mine.is_null() { Value::Null } else { json!(q.why) } })
        }
        None => Value::Null,
    };
    Ok(json!({ "paras": paras, "good": x.maybe(&format!("{at}.good")), "bad": x.maybe(&format!("{at}.bad")), "check": check }))
}

fn steps(x: &Cx, course: &str, unit: &str) -> Value {
    let at = format!("course.{course}.{unit}");
    let count = catalog::get(course).and_then(|c| c.unit(unit)).map_or(0, |u| u.steps);
    let step = |n: usize| json!({ "do": x.t(&format!("{at}.s{n}.do")), "why": x.t(&format!("{at}.s{n}.why")), "prompt": x.t(&format!("{at}.s{n}.prompt")) });
    json!({ "intro": x.t(&format!("{at}.intro")), "steps": (1..=count).map(step).collect::<Vec<_>>(), "outro": x.t(&format!("{at}.outro")) })
}

/// The words of a unit, for the helper. Units it does not help with have none.
pub fn words(x: &Cx, info: &Info, unit: &str) -> Out<String> {
    let u = info.unit(unit)?;
    let join = |v: Vec<String>| v.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(match u.kind.as_str() {
        "read" => {
            let v = reading(x, &info.key, unit)?;
            let mut parts: Vec<String> = v["paras"].as_array().into_iter().flatten().map(text).collect();
            parts.extend([text(&v["good"]), text(&v["bad"])]);
            join(parts)
        }
        "steps" => {
            let v = steps(x, &info.key, unit);
            let mut parts = vec![text(&v["intro"])];
            parts.extend(v["steps"].as_array().into_iter().flatten().flat_map(|s| [text(&s["do"]), text(&s["why"]), text(&s["prompt"])]));
            parts.push(text(&v["outro"]));
            join(parts)
        }
        "task" => match task::of(x, &info.key, unit)? {
            Some(t) => join([vec![t.scene, t.todo], t.prompt, t.goals].concat()),
            None => String::new(),
        },
        "chapter" => made::chapter_text(x, &info.key, unit)?,
        _ => String::new(),
    })
}

// ---------- changes ----------
pub fn enroll(x: &Cx, a: &Value) -> Rpc {
    let info = info(x, &s(a, "course"))?;
    join(x, &info.key)?;
    x.c.execute("UPDATE enrolled SET sample = 0 WHERE course = ?1", [&info.key])?;
    Ok(json!({}))
}

pub fn leave(x: &Cx, a: &Value) -> Rpc {
    x.c.execute("UPDATE enrolled SET left_at = ?2, fav = 0 WHERE course = ?1 AND left_at IS NULL", (s(a, "course"), x.now))?;
    Ok(json!({}))
}

pub fn open(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    // A chapter still being written can be looked at: the screen shows that it is coming.
    if !info.made && !info.unit(&unit)?.open {
        return Err(user("error.locked"));
    }
    join(x, &info.key)?;
    x.c.execute("UPDATE enrolled SET last_unit = ?2 WHERE course = ?1", (&info.key, &unit))?;
    if info.unit(&unit)?.status == "none" {
        set_unit(x, &info.key, &unit, "doing", None, info.sample)?;
    }
    Ok(json!({}))
}

pub fn fav(x: &Cx, a: &Value) -> Rpc {
    x.c.execute("UPDATE enrolled SET fav = ?2 WHERE course = ?1 AND left_at IS NULL", (s(a, "course"), a["on"] == true))?;
    Ok(json!({}))
}

/// The order can be chosen before the course is taken in: it is kept with a course that is not among the person's own.
pub fn seq(x: &Cx, a: &Value) -> Rpc {
    let info = info(x, &s(a, "course"))?;
    x.c.execute(
        "INSERT INTO enrolled (course, at, seq, left_at) VALUES (?1, ?2, ?3, ?2) ON CONFLICT (course) DO UPDATE SET seq = excluded.seq",
        (&info.key, x.now, a["on"] == true),
    )?;
    Ok(json!({}))
}

/// The unit after this one, and whether the course has come to its end.
pub fn after(x: &Cx, course: &str, unit: &str) -> Rpc {
    let info = info(x, course)?;
    let next = info.units.iter().skip_while(|u| u.key != unit).nth(1).map(|u| u.key.clone());
    Ok(json!({ "next": next, "finished": matches!(info.status, "done" | "failed") }))
}

pub fn done(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    let u = info.unit(&unit)?;
    if !u.open {
        return Err(user("error.locked"));
    }
    match u.kind.as_str() {
        "read" => {
            let asks = catalog::ask(x, &format!("course.{}.{unit}.check", info.key)).is_some();
            if asks && picked(x, &info.key, &unit)?["ok"] != true && u.status != "done" {
                return Err(user("error.locked"));
            }
        }
        "steps" => {}
        _ => return Err(user("error.bad_value")),
    }
    join(x, &info.key)?;
    if u.status != "done" {
        set_unit(x, &info.key, &unit, "done", None, false)?;
    }
    after(x, &info.key, &unit)
}

pub fn check(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    let at = format!("course.{}.{unit}", info.key);
    let q = catalog::ask(x, &format!("{at}.check")).ok_or_else(|| user("error.gone"))?;
    let pick = s(a, "option");
    let place = pick.parse::<usize>().ok().filter(|n| (1..=4).contains(n)).ok_or_else(|| user("error.bad_value"))?;
    let ok = catalog::order_of(&at)[place - 1] == 0;
    // Once right, it stays right.
    if picked(x, &info.key, &unit)?["ok"] != true {
        if info.unit(&unit)?.status == "none" {
            set_unit(x, &info.key, &unit, "doing", None, false)?;
        }
        x.c.execute("UPDATE units SET picked = ?3 WHERE course = ?1 AND unit = ?2", (&info.key, &unit, json!({ "pick": pick, "ok": ok }).to_string()))?;
    }
    Ok(json!({ "ok": ok, "why": q.why }))
}

pub fn remember(x: &Cx, a: &Value) -> Rpc {
    let mut ui = db::setting(x.c, "ui")?;
    if !ui.is_object() {
        ui = json!({});
    }
    let key = s(a, "key");
    if key.is_empty() || key.len() > 60 || a["value"].to_string().len() > 4000 {
        return Err(user("error.bad_value"));
    }
    ui[key] = a["value"].clone();
    db::put_setting(x.c, "ui", &ui)?;
    Ok(json!({}))
}

// ---------- the end of a course ----------
/// The next course to take: one like this that is not finished, else the next one in the list, from the start again at its end.
fn next(x: &Cx, course: &str) -> Out<Option<Info>> {
    let list = catalog::all();
    let place = list.iter().position(|c| c.key == course);
    let turned = (1..=list.len()).map(|n| &list[(place.unwrap_or(list.len() - 1) + n) % list.len()]).filter(|c| c.key != course);
    let mut open = vec![];
    for c in turned {
        let i = info(x, &c.key)?;
        if i.status != "done" {
            open.push(i);
        }
    }
    let cat = place.map(|p| list[p].cat.as_str());
    let like = open.iter().position(|i| Some(i.cat.as_str()) == cat).unwrap_or(0);
    Ok((!open.is_empty()).then(|| open.swap_remove(like)))
}

pub fn finish(x: &Cx, a: &Value) -> Rpc {
    let info = info(x, &s(a, "course"))?;
    let next = next(x, &info.key)?.map(|n| json!({ "key": n.key, "title": n.title, "art": n.art, "shape": n.shape }));
    let failed = info.units.iter().find(|u| u.need && u.status == "failed").map(|u| &u.key);
    Ok(json!({ "rev": db::rev(x.c)?, "course": info.json(x), "status": info.status, "score": info.score.map(num), "failed_unit": failed, "next": next, "topic": info.title }))
}

/// Removes what a person did in a course. The course itself stays.
pub fn wipe(x: &Cx, course: &str) -> Out<()> {
    for table in ["enrolled", "units", "task_time", "drafts", "subs", "tests"] {
        x.c.execute(&format!("DELETE FROM {table} WHERE course = ?1"), [course])?;
    }
    helper::forget(x, course)
}
