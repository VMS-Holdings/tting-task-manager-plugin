//! Settings kept here, not in the app's own page, and the list of people.
use crate::guard::{self, changed, has, list as items, maybe_whole, person, whole};
use crate::permits;
use crate::ptypes::KINDS;
use crate::store::{self, Cx, Rec, asked, fit, insert, put_prefs, save};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "prefs.save" => save_prefs(cx, &args["set"]),
        "person.save" => save_person(cx, args),
        _ => Err(not_found(method)),
    }
}

fn save_prefs(cx: &Cx, set: &Value) -> Rpc {
    let mut p = store::prefs(cx.c)?;
    if has(set, "me") {
        p["me"] = person(cx, &set["me"])?;
    }
    for key in ["high", "medium", "low"].into_iter().filter(|k| has(&set["due"], k)) {
        p["due"][key] = json!(maybe_whole(&set["due"][key], 0, 365)?);
    }
    if has(set, "soon") {
        p["soon"] = json!(whole(&set["soon"], 1, 1440)?);
    }
    if has(set, "review") {
        p["review"] = json!(whole(&set["review"], 0, 365)?);
    }
    if set["types"].is_object() {
        let now = permits::types(cx)?;
        for kind in KINDS.iter().filter(|k| has(&set["types"], k)) {
            let given = &set["types"][kind];
            let new = if given.is_null() { Value::Null } else { permit_type(given, &now[kind])? };
            permits::keep_type(cx, &mut p, kind, &new);
        }
    }
    for (group, key) in ["likelihood", "severity"].into_iter().filter_map(|g| Some((g, set["levels"][g].as_array()?))) {
        if key.len() != 5 {
            return Err(user("error.invalid"));
        }
        let usual = usual_levels(cx, group);
        let names = key.iter().zip(&usual).map(|(v, usual)| {
            let name = fit(v.as_str().unwrap_or_default(), 40)?;
            Ok(if name == *usual { String::new() } else { name })
        }).collect::<Out<Vec<_>>>()?;
        p["levels"][group] = json!(names);
    }
    if has(set, "bar") && !set["bar"].is_object() && !set["bar"].is_array() {
        p["bar"] = set["bar"].clone();
    }
    put_prefs(cx.c, &p)?;
    Ok(json!({ "prefs": p }))
}

/// A kind of permit as the person wrote it. What was not sent stays as it is.
fn permit_type(given: &Value, now: &Value) -> Rpc {
    let mut out = now.clone();
    if has(given, "point") {
        out["point"] = json!(guard::choice(&given["point"], &["must", "may"])?);
    }
    if has(given, "max") {
        out["max"] = json!(whole(&given["max"], 1, 24)?);
    }
    if has(given, "test") {
        out["test"] = json!(guard::need_text(given, "test", 200)?);
    }
    if has(given, "reading") {
        let r = &given["reading"];
        out["reading"] = if r.is_null() { Value::Null } else { json!({ "label": guard::need_text(r, "label", 200)?, "every": whole(&r["every"], 1, 1440)? }) };
    }
    if let Some(checks) = given["checks"].as_array() {
        let checks = checks.iter().map(|c| fit(c.as_str().unwrap_or_default(), 200)).collect::<Out<Vec<_>>>()?;
        out["checks"] = checks.into_iter().filter(|c| !c.is_empty()).take(30).collect();
    }
    if let Some(extra) = given["extra"].as_array() {
        let mut rows: Vec<Value> = vec![];
        for x in extra.iter().take(20) {
            let key = Some(fit(&s(x, "key"), 40)?).filter(|k| !k.is_empty()).unwrap_or_else(|| format!("x{}", rows.len() + 1));
            let mut row = json!({ "key": key, "label": guard::need_text(x, "label", 200)?, "must": x["must"] == true });
            if !items(&x["options"]).is_empty() {
                row["options"] = x["options"].clone();
            }
            rows.push(row);
        }
        out["extra"] = json!(rows);
    }
    Ok(out)
}

fn usual_levels(cx: &Cx, group: &str) -> Vec<String> {
    (1..=5).map(|n| cx.t(&format!("{group}.{n}"), &[])).collect()
}

/// The names of the steps of the table, the lowest first.
pub fn levels(cx: &Cx) -> Rpc {
    let kept = &store::prefs(cx.c)?["levels"];
    let names = |group: &str| -> Vec<String> {
        usual_levels(cx, group).into_iter().enumerate().map(|(n, usual)| kept[group][n].as_str().filter(|x| !x.is_empty()).map_or(usual, String::from)).collect()
    };
    Ok(json!({ "likelihood": names("likelihood"), "severity": names("severity") }))
}

// ---------- people ----------

fn save_person(cx: &Cx, args: &Value) -> Rpc {
    let old = args["id"].is_i64().then(|| asked(cx.c, "person", args)).transpose()?;
    let name = |now: Option<&Rec>| match now {
        Some(p) if !has(args, "name") => Ok(p.title.clone()),
        _ => guard::need_text(args, "name", 80),
    };
    let r = match old {
        None => insert(cx, "person", "", &name(None)?, &json!({ "dept": fit(&s(args, "dept"), 80)?, "from": null, "hidden": args["hidden"] == true }), args["sample"] == true)?,
        Some(mut r) => {
            let before = r.json();
            r.title = name(Some(&r))?;
            guard::put_text(args, "dept", 80, &mut r.data)?;
            if has(args, "hidden") {
                r.data["hidden"] = json!(args["hidden"] == true);
            }
            save(cx, &mut r)?;
            changed(cx, &r, &before, &[("title", "field.title"), ("dept", "field.dept"), ("hidden", "field.hidden")])?;
            r
        }
    };
    Ok(json!({ "person": { "id": r.id, "name": r.title, "dept": r.data["dept"], "hidden": r.data["hidden"], "from": r.data["from"] } }))
}

/// Every person written somewhere: people are `{id, name}` with a number, everything else has a title.
fn people_in(v: &Value, out: &mut HashSet<i64>) {
    match v {
        Value::Object(o) => {
            if let (Some(id), true) = (v["id"].as_i64(), o.contains_key("name")) {
                out.insert(id);
            }
            o.values().for_each(|x| people_in(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| people_in(x, out)),
        _ => {}
    }
}

fn person_row(r: &Rec, used: &HashSet<i64>) -> Value {
    let mut out = r.json();
    out["used"] = json!(used.contains(&r.id));
    out
}

fn used(cx: &Cx) -> Out<HashSet<i64>> {
    let mut out = HashSet::new();
    people_in(&store::prefs(cx.c)?["me"], &mut out);
    for kind in ["inspection", "action", "risk", "control", "job", "meeting", "permit"] {
        store::all(cx.c, kind)?.iter().for_each(|r| people_in(&r.data, &mut out));
    }
    Ok(out)
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let (f, used) = (&args["f"], used(cx)?);
    let mut all: Vec<Rec> = store::all(cx.c, "person")?.into_iter().filter(|r| store::shown(f, r)).collect();
    all.sort_by_key(|r| (r.title.to_lowercase(), r.id));
    let n = all.len();
    let rows: Vec<Value> = all.iter()
        .filter(|r| f["hidden"].as_bool().is_none_or(|want| want == (r.data["hidden"] == true)) && store::found(&args["q"], &[&r.title, r.text("dept")]))
        .map(|r| person_row(r, &used)).collect();
    Ok(store::page(rows, args, json!({ "counts": { "all": n }, "options": {} })))
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    Ok(person_row(&asked(cx.c, "person", args)?, &used(cx)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::bench::Bench;

    #[test]
    fn settings_keep_what_differs() {
        let b = Bench::new();
        let cx = &b.at("2026-12-30T10:00");
        let set = json!({ "me": { "name": "박서진" }, "due": { "high": 0, "low": null }, "levels": { "likelihood": ["거의 없음", "낮음", "", "높음", "늘"] } });
        let p = call(cx, "prefs.save", &json!({ "set": set })).unwrap()["prefs"].clone();
        assert_eq!((&p["due"], &p["me"]["name"]), (&json!({ "high": 0, "medium": 7, "low": null }), &json!("박서진")));
        assert_eq!(levels(cx).unwrap()["likelihood"], json!(["거의 없음", "낮음", "있을 수 있음", "높음", "늘"]));
        for bad in [json!({ "due": { "high": 366 } }), json!({ "due": { "high": 1.5 } }), json!({ "soon": 0 }), json!({ "types": { "hot": { "max": 30 } } })] {
            assert_eq!(call(cx, "prefs.save", &json!({ "set": bad })).unwrap_err().1, "error.invalid");
        }
        let hidden = call(cx, "person.save", &json!({ "name": "문가람", "dept": "설비팀", "hidden": true })).unwrap()["person"].clone();
        let rows = list(cx, &json!({ "kind": "person", "f": {} })).unwrap()["rows"].clone();
        assert_eq!((&rows[0]["title"], &rows[0]["used"], &rows[1]["used"]), (&json!("문가람"), &json!(false), &json!(true)));
        assert_eq!(list(cx, &json!({ "f": { "hidden": true } })).unwrap()["rows"][0]["id"], hidden["id"]);
    }
}
