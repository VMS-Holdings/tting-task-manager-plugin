//! What the tools read. Right answers and hidden points of questions, tests and stories never leave through here.
use crate::app::Cx;
use crate::rpc::{Out, Rpc, s};
use crate::tools::{TASKS, TESTS, done, tell};
use crate::{helper, learn, made, practice, settings, task, test, topics};
use serde_json::{Value, json};

/// Takes names out of an answer wherever they are.
fn without(v: &mut Value, names: &[&str]) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| !names.contains(&k.as_str()));
            m.values_mut().for_each(|v| without(v, names));
        }
        Value::Array(a) => a.iter_mut().for_each(|v| without(v, names)),
        _ => {}
    }
}

/// What says which one is meant takes no filter beside it.
fn alone(a: &Value, key: &str) -> Out<()> {
    let other = a.as_object().into_iter().flatten().find(|(k, v)| *k != key && !v.is_null() && !a[key].is_null());
    other.map_or(Ok(()), |(k, _)| Err(tell(format!("`{key}` does not go with `{k}`."))))
}

pub fn courses(x: &Cx, a: &Value) -> Rpc {
    alone(a, "course")?;
    let shown = |c: &learn::Info| {
        let mut v = c.json(x);
        without(&mut v, &["find", "person", "art", "shape", "groups", "need", "group"]);
        v
    };
    if !a["course"].is_null() {
        let info = learn::info(x, &s(a, "course"))?;
        let end = learn::finish(x, a)?;
        let mut v = json!({ "course": shown(&info), "failed_unit": end["failed_unit"], "next_course": { "key": end["next"]["key"], "title": end["next"]["title"] } });
        if info.made {
            v["wish"] = made::wish(x, &info.key)?;
        }
        return done(info.title, v);
    }
    let words = s(a, "text");
    let cats: Vec<&str> = a["cats"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut found = vec![];
    for key in learn::keys(x)? {
        let c = learn::info(x, &key)?;
        let fits = c.fits(x, &words)
            && (cats.is_empty() || cats.contains(&c.cat.as_str()))
            && a["mine"].as_bool().is_none_or(|mine| mine == c.enrolled_at.is_some())
            && a["favorite"].as_bool().is_none_or(|fav| fav == c.fav)
            && a["status"].as_str().is_none_or(|s| s == c.status);
        if fits {
            found.push(c);
        }
    }
    if a["sort"] == "name" {
        found.sort_by_key(|c| c.title.to_lowercase());
    } else {
        found.sort_by_key(|c| std::cmp::Reverse(c.at));
    }
    done(format!("{} courses.", found.len()), json!({ "courses": found.iter().map(shown).collect::<Vec<_>>() }))
}

/// The course and the unit of an answer, in short.
fn headed(mut v: Value) -> (String, Value) {
    let c = v["course"].take();
    v["course"] = json!({ "key": c["key"], "title": c["title"], "status": c["status"], "progress": c["progress"] });
    (s(&c, "title"), v)
}

pub fn unit(x: &Cx, a: &Value) -> Rpc {
    let kind = learn::here(x, a).and_then(|(info, unit)| Ok(info.unit(&unit)?.kind.clone()))?;
    match kind.as_str() {
        "task" => return Err(tell(format!("This unit is a task. Read it with `{TASKS}`."))),
        "test" | "quiz" => return Err(tell(format!("This unit is a test. Read it with `{TESTS}`."))),
        _ => {}
    }
    let (title, mut v) = headed(learn::unit(x, a)?);
    // The reason of a step teaches; the one of a question gives its answer away.
    if kind != "steps" {
        without(&mut v, &["answer", "why"]);
    }
    without(&mut v, &["art", "slow", "now", "rev"]);
    done(format!("{title}: {}", s(a, "unit")), v)
}

pub fn tasks(x: &Cx, a: &Value) -> Rpc {
    alone(a, "submission")?;
    if let Some(id) = a["submission"].as_i64() {
        let mut v = task::one_sub(x, id)?;
        without(&mut v, &["slow"]);
        return done(format!("Handed in for {}: {}", v["course"], v["unit"]), v);
    }
    if a["course"].is_null() && a["unit"].is_null() && a["before"].is_null() {
        let rows = task::list(x, a)?["rows"].take();
        return done(format!("{} tasks.", rows.as_array().map_or(0, Vec::len)), json!({ "tasks": rows }));
    }
    if a["course"].is_null() || a["unit"].is_null() {
        return Err(tell("One task needs both `course` and `unit`. Without any argument, the tasks of the user's courses are listed."));
    }
    let kind = learn::here(x, a).and_then(|(info, unit)| Ok(info.unit(&unit)?.kind.clone()))?;
    if kind != "task" {
        return Err(tell("This unit is no task."));
    }
    if !a["before"].is_null() {
        let mut v = task::older(x, a)?;
        without(&mut v, &["slow"]);
        return done("Earlier submissions.", v);
    }
    let (title, mut v) = headed(learn::unit(x, a)?);
    without(&mut v, &["slow", "now"]);
    done(format!("{title}: {}", s(a, "unit")), v)
}

pub fn tests(x: &Cx, a: &Value) -> Rpc {
    if a["course"].is_null() {
        let rows = test::list(x)?;
        return done(format!("{} tests.", rows.len()), json!({ "tests": rows }));
    }
    let info = learn::info(x, &s(a, "course"))?;
    let unit = info.units.iter().find(|u| matches!(u.kind.as_str(), "test" | "quiz")).ok_or_else(|| tell("This course has no test."))?;
    let (title, mut v) = headed(learn::unit(x, &json!({ "course": info.key, "unit": unit.key }))?);
    without(&mut v, &["answer", "why", "now", "rev"]);
    done(title, v)
}

pub fn sessions(x: &Cx, a: &Value) -> Rpc {
    alone(a, "session")?;
    if a["session"].is_null() {
        let mut v = practice::list(x, a)?;
        without(&mut v, &["rev"]);
        return done(format!("{} practices.", v["total"]), v);
    }
    let mut v = practice::view(x, &json!({ "id": a["session"] }))?;
    without(&mut v, &["answer", "why", "blocks", "art", "show_art", "slow", "rev", "now"]);
    done(format!("{} ({})", s(&v, "title"), s(&v, "state")), v)
}

pub fn helper(x: &Cx, a: &Value) -> Rpc {
    let mut v = helper::view(x, a)?;
    without(&mut v, &["answer", "why", "rev", "slow"]);
    for (n, m) in v["msgs"].as_array_mut().into_iter().flatten().enumerate() {
        m["n"] = json!(n);
    }
    done(if v["ok"] == true { "The talk with the helper." } else { "The helper has nothing to help with in this unit." }, v)
}

pub fn topics(x: &Cx, a: &Value) -> Rpc {
    let v = topics::view(x, a)?;
    done("A few topics. Another call gives others.", json!({ "topics": v["chips"], "found": v["found"] }))
}

pub fn settings(x: &Cx) -> Rpc {
    done("How courses are written for the user.", settings::writing(x)?)
}
