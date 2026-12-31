//! Between the words of an assistant and what the store keeps: names or ids for records, whole units for money, stages by name, moments
//! as the clock on the wall shows them.
use crate::cx::{self, Cx, How};
use crate::fields::{self, Edit, KINDS, Type};
use crate::more::{money, plain};
use crate::store;
use chrono::NaiveDateTime;
use plugin_kit::{App, db};
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Asked, Plan, done, tell};

/// Records named on a card.
const NAMED: usize = 5;
const MOST: usize = 500;

pub fn cx(app: &App) -> Cx {
    Cx::new(app, How::Assistant)
}

/// A call of the store. What it refuses, and its errors, come back in English that says what to do.
pub fn store_run(cx: &Cx, c: &Connection, method: &str, args: &Value) -> Rpc {
    let out = store::run(cx, c, method, args).map_err(|e| english(cx, e))?;
    match refusal(cx, &out) {
        Some(why) => Err(tell(why)),
        None => Ok(out),
    }
}

/// The text behind a key, for an assistant.
fn say(cx: &Cx, key: &str) -> String {
    cx.env.texts.t("en", key, &[])
}

pub fn english(cx: &Cx, e: Fault) -> Fault {
    if e.0 == USER_ERROR && e.1.starts_with("error.") { tell(format!("{} ({})", say(cx, &e.1), e.1)) } else { e }
}

fn refusal(cx: &Cx, out: &Value) -> Option<String> {
    let name = |v: &Value| v.as_str().unwrap_or_default().to_string();
    if out["dup"].is_object() {
        let d = &out["dup"];
        let place = if d["trashed"] == true { " in the trash. Restore it with customer_management_edit_trash instead" } else { ". Use that record" };
        return Some(format!("The {} {} (id {}) has this email or domain already{place}. Nothing was changed.", name(&d["kind"]), name(&d["name"]), d["id"]));
    }
    if let Some(bad) = out["bad"].as_array() {
        let each: Vec<String> = bad.iter().map(|b| format!("`{}`: {} ({})", name(&b["field"]), say(cx, &name(&b["error"])), name(&b["error"]))).collect();
        return Some(format!("Nothing was changed. {}", each.join(" ")));
    }
    if let Some(missing) = out["missing"].as_array() {
        let each: Vec<String> = missing.iter().map(name).collect();
        return Some(format!("Nothing was changed. This stage needs these fields filled in first: {}. Ask the user, then give them in `values`.", each.join(", ")));
    }
    if out["clash"].is_object() {
        return Some(format!("Nothing was changed: `{}` is {} by now. Read it again.", name(&out["clash"]["field"]), name(&out["clash"]["now_text"])));
    }
    if out["blocked"].is_object() {
        return Some(format!("Nothing was changed: the stage {} still has {} deals, counting the trash. Move them first.", name(&out["blocked"]["name"]), out["blocked"]["n"]));
    }
    match out["gone"].as_str()? {
        "trash" => Some("It is in the trash. Nothing was changed. Restore it first with customer_management_edit_trash.".into()),
        "merged" => Some(format!("It was merged into the record {}. Nothing was changed.", out["into"])),
        _ => Some("It is not there any more. Nothing was changed.".into()),
    }
}

/// One living record by its id or name. Several of one name are an error that lists them.
pub fn record(cx: &Cx, c: &Connection, v: &Value, kinds: &[&str]) -> Out<Value> {
    if let Some(id) = v.as_i64() {
        let rec = store::rec(cx, c, id)?.ok_or_else(|| tell(format!("There is no record {id}. customer_management_find gives the ids there are.")))?;
        let kind = rec["kind"].as_str().unwrap_or_default();
        if !kinds.contains(&kind) {
            return Err(tell(format!("The record {id} is a {kind}, not a {}.", kinds.join(" or "))));
        }
        return Ok(rec);
    }
    let name = v.as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| tell("A record is given by its id as a number, or by its name. Nothing was changed."))?;
    let found = store::run(cx, c, "find", &json!({ "q": name, "kinds": kinds, "limit": 100 }))?;
    let all: Vec<&Value> = KINDS.iter().flat_map(|k| found[*k].as_array().into_iter().flatten()).collect();
    let same: Vec<&Value> = all.iter().filter(|l| plain::key(l["name"].as_str().unwrap_or_default()) == plain::key(name)).copied().collect();
    let best = if same.is_empty() { &all } else { &same };
    match best[..] {
        [one] => Ok(store::rec(cx, c, one["id"].as_i64().unwrap_or(0))?.unwrap_or_default()),
        [] => Err(tell(format!("No {} is named {name}. Nothing was changed. An id is given as a number.", kinds.join(" or ")))),
        _ => {
            let each: Vec<String> = best.iter().take(20).map(|l| format!("id {}: {} {} ({})", l["id"], l["kind"].as_str().unwrap_or_default(), l["name"].as_str().unwrap_or_default(), l["sub"].as_str().unwrap_or_default())).collect();
            Err(tell(format!("{} records fit {name}. Nothing was changed. Ask the user which one, then give its id.\n{}", best.len(), each.join("\n"))))
        }
    }
}

pub fn id(rec: &Value) -> i64 {
    rec["id"].as_i64().unwrap_or(0)
}

/// 1 to 500 records, each once.
pub fn records(cx: &Cx, c: &Connection, v: &Value, kinds: &[&str]) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    for one in v.as_array().into_iter().flatten() {
        let rec = record(cx, c, one, kinds)?;
        if !out.iter().any(|r| r["id"] == rec["id"]) {
            out.push(rec);
        }
    }
    if out.is_empty() || out.len() > MOST { Err(tell(format!("Give 1 to {MOST} records. Nothing was changed."))) } else { Ok(out) }
}

/// Whole numbers of a list, each once.
pub fn ids(v: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = vec![];
    for id in v.as_array().into_iter().flatten().chain(Some(v)).filter_map(Value::as_i64) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn stage(c: &Connection, v: &Value) -> Out<i64> {
    let all = store::stages(c)?;
    let name = v.as_str().unwrap_or_default();
    let found = all.iter().find(|s| Some(s.id) == v.as_i64() || plain::key(&s.name) == plain::key(name));
    found.map(|s| s.id).ok_or_else(|| tell(format!("There is no stage {v}. The stages are: {}.", all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "))))
}

/// An amount in whole units, such as 12.5, as the smallest unit.
fn minor(cx: &Cx, c: &Connection, v: &Value) -> Out<Value> {
    let currency = store::currency(cx, c);
    let scaled = v.as_f64().map(|n| (n * 10_f64.powi(money::decimals(&currency) as i32)).round() as i64);
    scaled.map(|n| json!(n)).ok_or_else(|| tell(format!("{v} is no amount in {currency}. Give a number in whole units.")))
}

/// The value of a field in the form it is stored in. A value of another type is refused, not read as one that would fit.
fn stored(cx: &Cx, c: &Connection, kind: &str, key: &str, v: &Value) -> Out<Value> {
    if v.is_null() {
        return Ok(Value::Null);
    }
    let ty = fields::get(kind, key).map(|f| f.ty);
    let (fits, what) = match ty {
        Some(Type::Money) => (v.is_number(), "a number in whole units"),
        Some(Type::Int | Type::Percent) => (v.as_i64().is_some(), "a whole number"),
        Some(Type::Flag) => (v.is_boolean(), "true or false"),
        _ => (v.is_string(), "a text"),
    };
    if !fits {
        return Err(tell(format!("`{key}` must be {what}, not {v}. Nothing was changed.")));
    }
    match ty {
        Some(Type::Money) => minor(cx, c, v),
        Some(Type::Stage) => Ok(json!(stage(c, v)?)),
        _ => Ok(v.clone()),
    }
}

/// `values` of an assistant, ready for the store.
pub fn values(cx: &Cx, c: &Connection, kind: &str, v: &Value) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for (key, x) in v.as_object().into_iter().flatten() {
        if fields::get(kind, key).is_none_or(|f| f.edit == Edit::No) {
            let can: Vec<&str> = fields::of(kind).iter().filter(|f| f.edit != Edit::No).map(|f| f.key).collect();
            return Err(tell(format!("A {kind} has no field `{key}` to change. Nothing was changed. The fields are: {}.", can.join(", "))));
        }
        out.insert(key.clone(), stored(cx, c, kind, key, x)?);
    }
    Ok(out)
}

/// The conditions of `where`, all of which must hold, as the filter of a view.
pub fn filter(cx: &Cx, c: &Connection, kind: &str, v: &Value) -> Out<Value> {
    let quick = v.as_array().into_iter().flatten().map(|cond| condition(cx, c, kind, cond)).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "quick": quick, "any": [] }))
}

/// The screen leaves out a condition that is still being written. An assistant is told, as its answer would hold too much.
fn condition(cx: &Cx, c: &Connection, kind: &str, cond: &Value) -> Out<Value> {
    let (key, value, mut out) = (cond["key"].as_str().unwrap_or_default(), &cond["value"], cond.clone());
    let ty = fields::get(kind, key).map(|f| f.ty).ok_or_else(|| tell(format!("A {kind} has no field `{key}` to look at.")))?;
    out["value"] = match value {
        Value::Array(all) => Value::Array(all.iter().map(|x| stored(cx, c, kind, key, x)).collect::<Out<_>>()?),
        Value::Object(ends) => Value::Object(ends.iter().map(|(k, x)| Ok((k.clone(), stored(cx, c, kind, key, x)?))).collect::<Out<_>>()?),
        x => stored(cx, c, kind, key, x)?,
    };
    if let Type::Choice(all) = ty
        && let Some(odd) = value.as_array().into_iter().flatten().find(|x| x.as_str().is_none_or(|x| !all.contains(&x)))
    {
        return Err(tell(format!("`{key}` is never {odd}. It is one of: {}.", all.join(", "))));
    }
    if !store::is_whole(cx, kind, &out).map_err(|e| english(cx, e))? {
        return Err(tell(format!("`{}` of `{key}` does not work with the value {value}.", cond["op"].as_str().unwrap_or_default())));
    }
    Ok(out)
}

/// Refuses to sort by what is no field.
pub fn sorted(kind: &str, v: &Value) -> Out<()> {
    match v.as_array().into_iter().flatten().filter_map(|s| s["key"].as_str()).find(|k| fields::get(kind, k).is_none()) {
        Some(key) => Err(tell(format!("A {kind} has no field `{key}` to sort by."))),
        None => Ok(()),
    }
}

/// `YYYY-MM-DDTHH:MM` where the person is.
pub fn moment(v: &Value) -> Out<Value> {
    if v.is_null() {
        return Ok(Value::Null);
    }
    let read = v.as_str().and_then(|s| NaiveDateTime::parse_from_str(&s.trim().chars().take(16).collect::<String>().replace(' ', "T"), "%Y-%m-%dT%H:%M").ok());
    read.map(|t| json!(cx::moment(t.date(), t.time()))).ok_or_else(|| tell(format!("{v} is no moment. Give it as YYYY-MM-DDTHH:MM, in the user's own time.")))
}

pub fn wall(v: &Value) -> Value {
    v.as_i64().map_or(Value::Null, |ms| json!(cx::local(ms).format("%Y-%m-%dT%H:%M").to_string()))
}

/// An amount in whole units.
pub fn amount(cx: &Cx, c: &Connection, v: &Value) -> Value {
    v.as_i64().and_then(|n| money::plain(n, &store::currency(cx, c)).parse::<f64>().ok()).map_or(Value::Null, |n| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) })
}

/// Drops what is empty, so that an answer is short.
fn dense(mut v: Value) -> Value {
    if let Some(map) = v.as_object_mut() {
        map.retain(|_, x| !x.is_null() && *x != json!([]) && *x != "" && *x != json!({}) && *x != false);
    }
    v
}

/// A record as an assistant reads it.
pub fn shown(cx: &Cx, c: &Connection, r: &Value) -> Out<Value> {
    let mut v = r["v"].clone();
    let calc = &r["calc"];
    if r["kind"] == "deal" {
        let id = v["stage"].as_i64();
        v["stage"] = json!(store::stages(c)?.into_iter().find(|s| Some(s.id) == id).map(|s| s.name));
        v["prob"] = calc["prob"].clone();
        v["weighted"] = amount(cx, c, &calc["weighted"]);
    }
    for key in ["amount", "revenue"] {
        if !v[key].is_null() {
            v[key] = amount(cx, c, &v[key]);
        }
    }
    let next = &calc["next"];
    let more: Vec<&Value> = ["emails", "domains"].iter().flat_map(|k| r[*k].as_array().into_iter().flatten()).filter(|a| a["main"] != true).map(|a| &a["value"]).collect();
    Ok(dense(json!({
        "id": r["id"], "kind": r["kind"], "name": r["name"], "values": dense(v), "more_addresses": more, "sample": r["sample"], "in_trash": !r["deleted_at"].is_null(),
        "company": r["primary"]["name"].as_str().filter(|_| r["primary"]["kind"] == "company"), "created": wall(&r["created_at"]),
        "last_activity": wall(&calc["last_activity"]), "last_contact": wall(&calc["last_contact"]), "quiet_days": calc["quiet_days"],
        "next": dense(json!({ "id": next["id"], "title": next["title"], "at": wall(&next["at"]), "date": next["date"], "time": next["time"] })),
        "late_tasks": calc["late_tasks"].as_i64().filter(|n| *n > 0), "stuck": calc["stuck"], "stage_days": calc["stage_days"],
    })))
}

/// An activity or a task as an assistant reads it.
pub fn shown_act(a: &Value) -> Value {
    let names = |k: &str| a[k].as_array().into_iter().flatten().map(|l| json!({ "id": l["id"], "kind": l["kind"], "name": l["name"] })).collect::<Vec<_>>();
    let mut out = a.clone();
    if let Some(map) = out.as_object_mut() {
        for key in ["at", "end_at", "done_at"] {
            map.insert(key.into(), wall(&a[key]));
        }
        if a["type"] == "task" {
            map.remove("at");
        }
        map.insert("links".into(), json!(names("links")));
        map.insert("people".into(), names("people").iter().map(|p| p["name"].clone()).collect());
        map.insert("files".into(), a["files"].as_array().into_iter().flatten().map(|f| json!({ "id": f["id"], "name": f["name"] })).collect());
        map.insert("comments".into(), a["comments"].as_array().into_iter().flatten().map(|m| json!({ "id": m["id"], "text": m["body"], "at": wall(&m["at"]) })).collect());
    }
    dense(out)
}

/// The first names, and how many more there are.
pub fn names(a: &Asked, all: &[String]) -> String {
    let mut lines: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        lines.push(a.t("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    lines.join("\n")
}

pub fn name(rec: &Value) -> String {
    rec["name"].as_str().unwrap_or_default().to_string()
}

/// A value as the person reads it, in the language of the card.
pub fn value_text(a: &Asked, kind: &str, key: &str, v: &Value) -> String {
    let mut cx = cx(a.app);
    cx.env.lang = a.lang.into();
    if v.is_null() { cx.t("none", &[]) } else { store::value_text(&cx, a.db, kind, key, v) }
}

/// A new record, named in the answer as it is called then.
pub fn added(app: &App, said: &'static str, ask: Value) -> Plan {
    let (cx, work) = (cx(app), change(app, "rec.add", ask, ""));
    Plan::quiet(move |c| {
        let out = work(c)?["result"].clone();
        let rec = record(&cx, c, &out["id"], &KINDS)?;
        done(format!("{said} {}.", name(&rec)), out)
    })
}

/// A change through the store, as the work of a plan. The answer keeps only what the assistant can use next.
pub fn change(app: &App, method: &'static str, args: Value, said: impl Into<String>) -> impl FnOnce(&Connection) -> Rpc + 'static {
    let (cx, said) = (cx(app), said.into());
    move |c| {
        let out = store_run(&cx, c, method, &args)?;
        db::bump(c)?;
        let kept: Map<String, Value> = ["id", "n", "batch", "next", "kept"].iter().filter(|k| !out[**k].is_null()).map(|k| (k.to_string(), out[*k].clone())).collect();
        done(said, Value::Object(kept))
    }
}
