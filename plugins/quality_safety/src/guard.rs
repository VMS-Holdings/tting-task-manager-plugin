//! Shared by risks, jobs, permits and settings: reading what was sent, what stands in the way, and the lines of history.
use crate::clock;
use crate::store::{self, Change, Cx, Rec, fit};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

// ---------- what stands in the way ----------

pub fn block(why: &str, vars: Value) -> Value {
    json!({ "why": why, "vars": vars })
}

pub fn blocked(blocks: Vec<Value>) -> Value {
    json!({ "blocked": blocks })
}

/// For a change of state: the screen must have seen exactly this revision, also when it wants to overwrite.
pub fn outdated(rec: &Rec, args: &Value) -> bool {
    args["rev"].as_i64().is_some_and(|r| r != rec.rev)
}

// ---------- reading ----------

pub fn has(set: &Value, key: &str) -> bool {
    set.get(key).is_some()
}

pub fn put_text(set: &Value, key: &str, max: usize, data: &mut Value) -> Out<()> {
    if has(set, key) {
        data[key] = json!(fit(set[key].as_str().unwrap_or_default(), max)?);
    }
    Ok(())
}

pub fn put_choice(set: &Value, key: &str, of: &[&str], data: &mut Value) -> Out<()> {
    if has(set, key) {
        data[key] = json!(choice(&set[key], of)?);
    }
    Ok(())
}

pub fn choice(v: &Value, of: &[&str]) -> Out<String> {
    v.as_str().filter(|x| of.contains(x)).map(String::from).ok_or_else(|| user("error.invalid"))
}

pub fn whole(v: &Value, from: i64, to: i64) -> Out<i64> {
    let n = v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 1e9).map(|f| f as i64));
    n.filter(|n| (from..=to).contains(n)).ok_or_else(|| user("error.invalid"))
}

/// Empty stays empty.
pub fn maybe_whole(v: &Value, from: i64, to: i64) -> Out<Option<i64>> {
    if v.is_null() || v == "" { Ok(None) } else { whole(v, from, to).map(Some) }
}

pub fn put_who(cx: &Cx, set: &Value, key: &str, data: &mut Value) -> Out<()> {
    if has(set, key) {
        data[key] = person(cx, &set[key])?;
    }
    Ok(())
}

/// A person given as `{id}`, `{name}` or only the id.
pub fn person(cx: &Cx, v: &Value) -> Out<Value> {
    if v.is_i64() { store::who(cx, &json!({ "id": v })) } else { store::who(cx, v) }
}

/// `v` with its people marked as made up, so that a new name goes away together with the example it is written in.
pub fn of_sample(v: &Value, sample: bool) -> Value {
    let mut out = v.clone();
    if !sample {
        return out;
    }
    let mark = |p: &mut Value| {
        if p["name"].is_string() {
            p["sample"] = json!(true);
        }
    };
    for key in ["owner", "holder", "lead", "assignee"] {
        out.get_mut(key).into_iter().for_each(mark);
    }
    for p in out.get_mut("crew").and_then(Value::as_array_mut).into_iter().flatten() {
        if p["who"].is_object() { mark(&mut p["who"]) } else { mark(p) }
    }
    out
}

/// True when one of the records named is an example: what is made from it is one too.
pub fn from_sample(cx: &Cx, kind: &str, v: &Value) -> Out<bool> {
    let all = if v.is_array() { v.clone() } else { json!([v]) };
    Ok(found(cx, kind, &all)?.iter().any(|r| r.sample))
}

pub fn need_person(cx: &Cx, v: &Value) -> Out<Value> {
    let p = person(cx, v)?;
    if p.is_null() { Err(user("error.required")) } else { Ok(p) }
}

/// The given person, else the one whose computer this is.
pub fn person_or_me(cx: &Cx, v: &Value) -> Out<Value> {
    let p = person(cx, v)?;
    if p.is_null() { person(cx, &store::prefs(cx.c)?["me"]) } else { Ok(p) }
}

pub fn need_text(args: &Value, key: &str, max: usize) -> Out<String> {
    let t = fit(args[key].as_str().unwrap_or_default(), max)?;
    if t.is_empty() { Err(user("error.required")) } else { Ok(t) }
}

/// Typed local time or milliseconds.
pub fn moment(v: &Value) -> Out<i64> {
    v.as_i64().or_else(|| clock::typed(v.as_str()?)).ok_or_else(|| user("error.invalid"))
}

/// A reference kept as an id or as `{id, title}`.
pub fn id_of(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v["id"].as_i64())
}

/// The ids in a list that still name a record of this kind, each once.
pub fn known(cx: &Cx, kind: &str, v: &Value) -> Out<Vec<i64>> {
    let mut out = vec![];
    for id in list(v).iter().filter_map(id_of) {
        if !out.contains(&id) && store::find(cx.c, kind, id)?.is_some() {
            out.push(id);
        }
    }
    Ok(out)
}

pub fn found(cx: &Cx, kind: &str, v: &Value) -> Out<Vec<Rec>> {
    let mut out = vec![];
    for id in list(v).iter().filter_map(id_of) {
        out.extend(store::find(cx.c, kind, id)?);
    }
    Ok(out)
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// A new id such as `t3` that no item of the list has.
pub fn next_id(prefix: &str, items: &[Value]) -> String {
    let last = items.iter().filter_map(|x| x["id"].as_str()?.strip_prefix(prefix)?.parse::<u32>().ok()).max();
    format!("{prefix}{}", last.unwrap_or(0) + 1)
}

pub fn names<'a>(items: impl IntoIterator<Item = &'a Value>) -> String {
    items.into_iter().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", ")
}

// ---------- history ----------

pub fn stamp(ms: i64) -> String {
    clock::local(ms).format("%Y-%m-%d %H:%M").to_string()
}

/// A value as a person reads it. One code becomes the key of its text, which the screen translates.
fn words(cx: &Cx, field: &str, v: &Value) -> Option<String> {
    let of = |group: &str| v.as_str().map(|x| format!("{group}.{x}"));
    let text = match (field, v) {
        (_, Value::Null) => return None,
        ("field.start" | "field.end" | "field.at", Value::Number(_)) => stamp(v.as_i64()?),
        ("field.type", Value::String(x)) => ["control_type", "hazard"].iter().map(|g| format!("{g}.{x}")).find(|k| cx.t(k, &[]) != *k)?,
        ("field.evidence", _) => of("risk_kind")?,
        ("field.verify", _) => of("verify")?,
        ("field.accept", _) => format!("level.{v}"),
        ("field.state", Value::String(x)) => format!("status.{}", if x == "stopped" { "control_stopped" } else { x }),
        ("field.hazards", Value::Array(a)) => a.iter().filter_map(|x| Some(cx.t(&format!("hazard.{}", x.as_str()?), &[]))).collect::<Vec<_>>().join(", "),
        ("field.target", Value::Object(_)) => format!("{} × {}", v["likelihood"], v["severity"]),
        ("field.extra", Value::Object(o)) => o.values().filter_map(Value::as_str).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
        ("kind.register" | "kind.risk" | "kind.job" | "kind.checklist", _) => {
            let refs = if v.is_array() { v.clone() } else { json!([v]) };
            found(cx, field.trim_start_matches("kind."), &refs).ok()?.iter().map(|r| r.title.clone()).collect::<Vec<_>>().join(", ")
        }
        (_, Value::Bool(b)) => if *b { "common.yes" } else { "common.no" }.into(),
        (_, Value::Object(_)) => v["name"].as_str().or_else(|| v["title"].as_str())?.into(),
        (_, Value::Array(a)) => {
            let one = |x: &Value| x["name"].as_str().or_else(|| x["title"].as_str()).or_else(|| x["who"]["name"].as_str()).map(String::from);
            a.iter().filter_map(one).collect::<Vec<_>>().join(", ")
        }
        (_, Value::String(x)) => x.clone(),
        (_, Value::Number(n)) => n.to_string(),
    };
    (!text.is_empty()).then_some(text)
}

/// One line for each field that is not what it was. `fields` pairs a key of the data with the key of its name.
pub fn changed(cx: &Cx, rec: &Rec, before: &Value, fields: &[(&str, &str)]) -> Out<bool> {
    let after = rec.json();
    let mut any = false;
    for (key, field) in fields.iter().filter(|(key, _)| before[key] != after[key]) {
        any = true;
        let (old, new) = (words(cx, field, &before[key]), words(cx, field, &after[key]));
        if old != new {
            store::log(cx, rec, "did.changed", &json!({}), Some(Change { field, old, new }))?;
        }
    }
    Ok(any)
}

/// A line for a move from one status to another. `old` and `new` are the keys of their texts.
pub fn moved(cx: &Cx, rec: &Rec, what: &str, vars: Value, old: &str, new: &str) -> Out<()> {
    store::log(cx, rec, what, &vars, Some(Change { field: "field.status", old: Some(old.into()), new: Some(new.into()) }))
}

/// A line that says something in words, such as a reason.
pub fn noted(cx: &Cx, rec: &Rec, what: &str, field: &str, text: &str) -> Out<()> {
    store::log(cx, rec, what, &json!({}), Some(Change { field, old: None, new: (!text.is_empty()).then(|| text.into()) }))
}

#[cfg(test)]
pub mod bench {
    //! An empty plugin in memory, at a moment that the test picks.
    use super::*;
    use plugin_kit::Env;
    use plugin_kit::rusqlite::Connection;

    pub struct Bench {
        pub c: Connection,
        pub env: Env,
    }

    impl Bench {
        pub fn new() -> Self {
            let c = Connection::open_in_memory().unwrap();
            c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            Bench { c, env: Env { lang: "ko".into(), texts: plugin_kit::text::Texts::load(dir), ..Env::default() } }
        }

        pub fn at(&self, typed: &str) -> Cx<'_> {
            Cx { c: &self.c, env: &self.env, who: "박서진".into(), now: clock::typed(typed).unwrap() }
        }

        pub fn sign(&self, cx: &Cx) -> String {
            store::put_file(cx, "sign", "s.png", &[0x89, b'P', b'N', b'G', 1]).unwrap()
        }
    }

    pub fn whys(answer: &Value) -> Vec<String> {
        list(&answer["blocked"]).iter().map(|b| b["why"].as_str().unwrap().trim_start_matches("block.").to_string()).collect()
    }
}
