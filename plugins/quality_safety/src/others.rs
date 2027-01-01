//! What other plugins give here, and the dates this one gives them.
use crate::app;
use crate::clock;
use crate::store;
use chrono::{DateTime, NaiveDate};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

const STAFF: &str = "hr_records";
const STOCK: &str = "inventory";
/// The words the app refuses with when the other plugin is not there at all.
const NOT_THERE: [&str; 5] = ["is not running", "is not installed", "requires.plugins", "is not in range", "does not provide"];
const SHOWN: usize = 50;
const KEPT_ITEMS: usize = 500;
const DATES: usize = 500;

/// The answer and, when it is an earlier one, when it came. Null when the other plugin is not there.
fn heard(app: &App, plugin: &str, method: &str, args: Value, keep: impl FnOnce(&Value, &Value) -> Value) -> Out<(Value, Value)> {
    let answer = app.host.plugin(plugin, method, args);
    let c = app.db()?;
    let key = format!("from_{plugin}");
    let kept = db::setting(&c, &key)?;
    Ok(match answer {
        Ok(v) => {
            db::put_setting(&c, &key, &json!({ "rows": keep(&v, &kept["rows"]), "at": now_ms() }))?;
            (v, Value::Null)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&c, &key, &Value::Null)?;
            (Value::Null, Value::Null)
        }
        Err(e) => {
            eprintln!("{plugin} not read: {e}");
            (Value::Null, kept)
        }
    })
}

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn staff(app: &App, args: &Value) -> Rpc {
    let (now, kept) = heard(app, STAFF, "hr_records_own_staff", json!({}), |v, _| {
        rows(&v["result"]["people"]).map(|p| json!({ "id": p["id"], "name": p["name"], "dept": p["dept"], "left": p["left"] })).collect()
    })?;
    let (people, at) = if now.is_null() { (&kept["rows"], kept["at"].clone()) } else { (&now["result"]["people"], Value::Null) };
    let today = clock::iso(clock::day(now_ms()));
    let c = app.db()?;
    let taken: Vec<Value> = store::all(&c, "person")?.into_iter().map(|p| p.data["from"].clone()).filter(Value::is_object).collect();
    let mut out = vec![];
    for p in rows(people) {
        let (name, dept) = (s(p, "name"), s(p, "dept"));
        let from = json!({ "plugin": STAFF, "id": p["id"] });
        let gone = p["left"].as_str().is_some_and(|d| d < today.as_str());
        if name.is_empty() || gone || taken.contains(&from) || !store::found(&args["q"], &[&name, &dept]) {
            continue;
        }
        out.push(json!({ "name": name, "dept": dept, "from": from }));
    }
    out.truncate(SHOWN);
    Ok(json!({ "at": if out.is_empty() { Value::Null } else { at }, "rows": out }))
}

fn stock(app: &App, args: &Value) -> Rpc {
    let plain = |i: &Value| json!({ "id": i["id"], "name": s(i, "name"), "detail": s(i, "detail"), "sku": s(i, "sku") });
    let (now, kept) = heard(app, STOCK, "inventory_own_items", json!({ "text": s(args, "q"), "limit": 20 }), |v, before| {
        let new: Vec<Value> = rows(&v["result"]["items"]).map(plain).collect();
        let old = rows(before).filter(|b| !new.iter().any(|n| n["id"] == b["id"])).cloned();
        new.iter().cloned().chain(old).take(KEPT_ITEMS).collect()
    })?;
    if !now.is_null() {
        return Ok(json!({ "rows": rows(&now["result"]["items"]).map(plain).collect::<Vec<_>>(), "at": null }));
    }
    let out: Vec<&Value> = rows(&kept["rows"]).filter(|i| store::found(&args["q"], &[&s(i, "name"), &s(i, "sku")])).take(20).collect();
    Ok(json!({ "at": if out.is_empty() { Value::Null } else { kept["at"].clone() }, "rows": out }))
}

/// Days without samples, names, notes and scores: what a calendar may show.
pub fn dates(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let cx = &app::cx(&c, &env, "")?;
    let read = |k: &str| DateTime::parse_from_rfc3339(args[k].as_str().unwrap_or_default()).map(|t| t.timestamp_millis()).map_err(|_| user("error.invalid"));
    let (from, to) = (read("from")?, read("to")?);
    let mut out: Vec<(NaiveDate, String, Value)> = vec![];
    let mut add = |kind: &str, id: i64, title: &str, date: &Value, time: &Value| {
        let Some(day) = date.as_str().and_then(clock::date) else { return };
        let time = time.as_str().filter(|t| t.len() == 5);
        let begins = clock::typed(&format!("{}T{}", clock::iso(day), time.unwrap_or("00:00"))).unwrap_or(i64::MIN);
        // A whole day counts while any of it is still ahead.
        let ahead = if time.is_some() { begins >= from } else { day >= clock::day(from) };
        if ahead && begins < to {
            out.push((day, time.unwrap_or_default().into(), json!({ "id": id, "kind": kind, "title": title, "date": clock::iso(day), "time": time })));
        }
    };
    for a in store::all(cx.c, "action")? {
        if !a.sample && !a.archived && ["todo", "doing"].contains(&a.status.as_str()) {
            add("action", a.id, &a.title, &a.data["due"], &a.data["time"]);
        }
    }
    let risks = app::with(cx, "list", &json!({ "kind": "risk", "f": { "tab": "open" }, "limit": 5000 }))?;
    for r in rows(&risks["rows"]).filter(|r| r["sample"] != true && r["status"] == "open") {
        let (id, title) = (r["id"].as_i64().unwrap_or(0), s(r, "title"));
        add("review", id, &title, &r["next_review"], &Value::Null);
        add("acceptance", id, &title, &r["accepted_until"], &Value::Null);
    }
    out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let more = out.len() > DATES;
    out.truncate(DATES);
    Ok(json!({ "dates": out.into_iter().map(|x| x.2).collect::<Vec<_>>(), "more": more }))
}

pub fn call(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "staff" => staff(app, args),
        "stock" => stock(app, args),
        _ => Err(not_found(method)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::This;
    use crate::tools::DATES;
    use std::sync::Arc;

    fn open() -> Arc<App> {
        App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    #[test]
    fn staff_of_another_plugin_comes_late_and_not_at_all() {
        let app = open();
        let people = json!([{ "id": "9", "name": "배아린", "dept": "품질팀", "joined": "2020-01-01", "left": null }, { "id": "10", "name": "백시온", "dept": null, "joined": "2020-01-01", "left": "2021-01-01" }]);
        let given = people.clone();
        app.host.stand_in(move |_, p| if p["method"] == "hr_records_own_staff" { Ok(json!({ "summary": "2 people", "result": { "people": given } })) } else { Err("inventory is not running".into()) });
        let got = app.call("staff", &json!({ "q": "" })).unwrap();
        assert_eq!(got, json!({ "at": null, "rows": [{ "name": "배아린", "dept": "품질팀", "from": { "plugin": "hr_records", "id": "9" } }] }));
        assert_eq!(app.call("staff", &json!({ "q": "없는" })).unwrap()["rows"], json!([]));
        // Late: what came last, with its day.
        app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
        let got = app.call("staff", &json!({ "q": "품질" })).unwrap();
        assert!(got["at"].is_i64() && got["rows"][0]["name"] == "배아린", "{got}");
        // Not there: nothing is shown, also not what was kept.
        app.host.stand_in(|_, _| Err("hr_records is not running".into()));
        assert_eq!(app.call("staff", &json!({})).unwrap(), json!({ "at": null, "rows": [] }));
        app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
        assert_eq!(app.call("staff", &json!({})).unwrap(), json!({ "at": null, "rows": [] }));
    }

    #[test]
    fn items_of_the_stock_are_suggested() {
        let app = open();
        app.host.stand_in(|_, p| {
            assert_eq!((&p["method"], &p["args"]["limit"]), (&json!("inventory_own_items"), &json!(20)));
            assert_eq!(p["args"]["text"], "감속");
            Ok(json!({ "summary": "1 item.", "result": { "total": 1, "items": [{ "id": 3, "name": "감속기 축", "detail": "", "sku": "AX-10", "stock": 4 }] } }))
        });
        let row = json!({ "id": 3, "name": "감속기 축", "detail": "", "sku": "AX-10" });
        assert_eq!(app.call("stock", &json!({ "q": "감속" })).unwrap(), json!({ "at": null, "rows": [row] }));
        app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
        let late = app.call("stock", &json!({ "q": "ax" })).unwrap();
        assert!(late["at"].is_i64() && late["rows"] == json!([row]));
        assert_eq!(app.call("stock", &json!({ "q": "볼트" })).unwrap()["rows"], json!([]));
        app.host.stand_in(|_, _| Err("inventory is not running".into()));
        assert_eq!(app.call("stock", &json!({ "q": "ax" })).unwrap(), json!({ "at": null, "rows": [] }));
    }

    #[test]
    fn dates_leave_out_samples_names_and_what_is_done() {
        let app = open();
        let me = json!({ "name": "박서진" });
        let action = |title: &str, due: &str, more: Value| {
            let mut set = json!({ "title": title, "due": due, "assignee": me });
            more.as_object().into_iter().flatten().for_each(|(k, v)| set[k] = v.clone());
            app.call("action.save", &json!({ "set": set })).unwrap()["record"]["id"].clone()
        };
        action("늦은 것", "2027-01-03", json!({ "time": "09:30" }));
        action("이른 것", "2027-01-02", json!({}));
        action("다음 달", "2027-02-01", json!({}));
        let done = action("끝난 것", "2027-01-02", json!({}));
        app.call("action.move", &json!({ "id": done, "to": "done" })).unwrap();
        let ask = |from: &str, to: &str| {
            let at = |d: &str| clock::local(clock::typed(d).unwrap()).to_rfc3339();
            app.call(DATES, &json!({ "from": at(from), "to": at(to) })).unwrap()["result"].clone()
        };
        let got = ask("2027-01-01T00:00", "2027-02-01T00:00");
        assert_eq!(got["dates"].as_array().unwrap().iter().map(|d| (d["title"].clone(), d["time"].clone())).collect::<Vec<_>>(), [(json!("이른 것"), Value::Null), (json!("늦은 것"), json!("09:30"))]);
        assert!(got["more"] == false && !got.to_string().contains("박서진"));
        assert_eq!(ask("2027-01-02T12:00", "2027-01-03T09:30")["dates"].as_array().unwrap().len(), 1);
        let why = app.call(DATES, &json!({ "from": "x", "to": "x" })).unwrap_err().1;
        assert!(why.contains("RFC 3339") || why.contains("moment"), "{why}");
        assert!(app.call("share.dates", &json!({})).is_err());
        app.call("sample.load", &json!({})).unwrap();
        assert_eq!(ask("2027-01-01T00:00", "2027-02-01T00:00"), got);
    }
}
