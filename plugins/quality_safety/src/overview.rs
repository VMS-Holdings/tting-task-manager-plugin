//! What the screen knows from the start, the page of today, and the notices.
use crate::app;
use crate::clock::{self, MINUTE};
use crate::store::{self, Cx, Rec};
use crate::{inspections, permits, prefs};
use chrono::{Days, NaiveDate};
use plugin_kit::rpc::{Out, Rpc, not_found, s};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, db};

const LIVE: [&str; 4] = ["working", "paused", "expired", "returned"];
/// A pause longer than this means the app was off.
const AWAY: i64 = 5 * MINUTE;
const LAST_LOOK: &str = "last_look";
const NOTHING_YET: &str = "SELECT NOT EXISTS (SELECT 1 FROM records WHERE kind <> 'person')";

fn rows(cx: &Cx, kind: &str, f: Value) -> Out<Vec<Value>> {
    let page = app::with(cx, "list", &json!({ "kind": kind, "f": f, "limit": 5000 }))?;
    Ok(page["rows"].as_array().cloned().unwrap_or_default())
}

/// The day `n` days before today.
fn back(today: NaiveDate, n: i64) -> NaiveDate {
    today.checked_sub_days(Days::new(n.max(0) as u64)).unwrap_or(today)
}

// ---------- what to look at ----------

struct Todo {
    /// The most urgent first.
    rank: u8,
    hot: bool,
    /// Longest waiting first among equals.
    order: i64,
    row: Value,
}

fn labelled(r: &Value) -> String {
    [s(r, "no"), s(r, "title")].join(" ").trim().to_string()
}

fn todo(cx: &Cx) -> Out<Vec<Todo>> {
    let today = cx.today();
    let mut out: Vec<Todo> = vec![];
    let mut add = |rank: u8, hot: bool, order: i64, r: &Value, icon: &str, why: &str, vars: Value, act: &str, go: Option<&str>| {
        let kind = r["kind"].as_str().unwrap_or_default();
        let mut to = json!({ "kind": kind, "id": r["id"] });
        if let Some(go) = go {
            to["do"] = json!(go);
        }
        let row = json!({ "key": format!("{kind}-{}", r["id"]), "tone": if hot { "risk" } else { "warn" }, "icon": icon, "title": labelled(r), "sample": r["sample"],
            "why": format!("todo.{why}"), "vars": vars, "act": format!("todo_act.{act}"), "go": to });
        out.push(Todo { rank, hot, order, row });
    };
    for r in rows(cx, "job", json!({}))? {
        let halted = r["halt"].is_object() || r["stages"].as_array().into_iter().flatten().any(|x| x["state"] == "stop");
        if r["status"] == "stopped" || r["status"] == "working" && halted {
            add(0, true, r["updated"].as_i64().unwrap_or(0), &r, "octagon-x", "job_stopped", json!({}), "job", None);
        }
    }
    for r in rows(cx, "permit", json!({}))? {
        let end = r["end"].as_i64().unwrap_or(0);
        if r["status"] == "expired" {
            add(1, true, end, &r, "clock", "permit_expired", json!({ "ms": (cx.now - end).max(0) }), "expired", Some("return"));
        } else if r["reading_late"] == true {
            let whole = store::get(cx.c, "permit", r["id"].as_i64().unwrap_or(0)).and_then(|p| permits::detail(cx, &json!({ "id": p.id })))?;
            let due = whole["next_reading"].as_i64().unwrap_or(cx.now);
            add(2, true, due, &r, "timer", "reading_late", json!({ "label": whole["form"]["reading"]["label"], "ms": (cx.now - due).max(0) }), "reading", Some("read"));
        }
    }
    for r in rows(cx, "action", json!({}))?.iter().filter(|r| r["late"] == true) {
        let n = r["late_days"].as_i64().unwrap_or(0);
        let who = r["assignee"]["name"].as_str().unwrap_or_default();
        add(3, true, -n, r, "list-checks", if who.is_empty() { "action_late" } else { "action_late_who" }, json!({ "n": n, "name": who }), "action", None);
    }
    for r in rows(cx, "inspection", json!({ "status": "approval" }))? {
        add(4, false, r["updated"].as_i64().unwrap_or(0), &r, "clipboard-check", "approval", json!({}), "approval", Some("approve"));
    }
    for r in rows(cx, "risk", json!({}))?.iter().filter(|r| r["review_due"] == true && r["status"] == "open") {
        let Some(day) = r["next_review"].as_str().and_then(clock::date) else { continue };
        let n = (day - today).num_days();
        add(5, false, n, r, "triangle-alert", if n < 0 { "review_late" } else { "review" }, json!({ "n": n.abs() }), "review", Some("review"));
    }
    out.sort_by_key(|t| (t.rank, t.order));
    Ok(out)
}

// ---------- the page of today ----------

fn percent(n: usize, of: usize) -> Value {
    if of == 0 { Value::Null } else { json!((n as f64 * 100.0 / of as f64).round() as i64) }
}

/// Real records only, as soon as there is one of any kind.
fn counted(cx: &Cx) -> Out<bool> {
    Ok(db::count(cx.c, "SELECT EXISTS (SELECT 1 FROM records WHERE sample = 0 AND kind <> 'person')", [])? > 0)
}

fn tiles(cx: &Cx, days: i64) -> Rpc {
    let own = counted(cx)?;
    let counts = |sample: bool| !own || !sample;
    let first = back(cx.today(), days - 1);
    let (mut clean, mut finished, mut handled, mut flags) = (0, 0, 0, 0);
    for r in store::all(cx.c, "inspection")?.iter().filter(|r| r.status == "done" && counts(r.sample)) {
        let whole = inspections::state(cx, r)?;
        if whole["finished"].as_i64().is_none_or(|at| clock::day(at) < first) {
            continue;
        }
        let n = |key: &str| whole[key].as_array().map_or(0, Vec::len);
        let flagged = n("flagged");
        finished += 1;
        clean += usize::from(flagged == 0);
        handled += flagged - n("undecided");
        flags += flagged;
    }
    let sum = |rows: Vec<Value>, yes: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| counts(r["sample"] == true) && yes(r)).count();
    let live = sum(rows(cx, "permit", json!({}))?, &|r| r["status"].as_str().is_some_and(|x| LIVE.contains(&x)));
    let late = sum(rows(cx, "action", json!({}))?, &|r| r["late"] == true);
    Ok(json!({ "pass": { "pct": percent(clean, finished), "n": clean, "of": finished }, "handled": { "pct": percent(handled, flags), "n": handled, "of": flags }, "permits": live, "late": late }))
}

fn jobs_now(cx: &Cx) -> Out<Vec<Value>> {
    let day = clock::iso(cx.today());
    let on_now = |r: &Value| r["day"] == day.as_str() && r["status"] != "cancelled" || r["status"] == "working" || r["status"] == "stopped";
    Ok(rows(cx, "job", json!({}))?.into_iter().filter(on_now).collect())
}

/// What the widgets show: no names of people and nothing that was written about a problem, since anyone beside the screen reads along.
fn glance(cx: &Cx) -> Rpc {
    let todo: Vec<Value> = todo(cx)?.into_iter().map(|t| json!({ "why": t.row["why"], "hot": t.hot, "go": { "kind": t.row["go"]["kind"], "id": t.row["go"]["id"] } })).collect();
    let own = counted(cx)?;
    let live = |r: &Value| (!own || r["sample"] != true) && r["status"].as_str().is_some_and(|x| LIVE.contains(&x));
    let mut permits: Vec<Value> = rows(cx, "permit", json!({}))?.into_iter().filter(live).collect();
    let turn = |r: &Value| match r["status"].as_str() { Some("expired") => 0, Some("returned") => 2, _ => 1 };
    permits.sort_by_key(|r| (turn(r), r["end"].as_i64()));
    let permits: Vec<Value> = permits.iter().map(|r| pick(r, &["id", "no", "type", "zone", "place", "status", "end", "left_ms", "soon", "reading_late"])).collect();
    let jobs: Vec<Value> = jobs_now(cx)?.iter().map(|r| pick(r, &["id", "title", "status", "stages"])).collect();
    let empty = db::count(cx.c, NOTHING_YET, [])? > 0;
    Ok(json!({ "rev": db::rev(cx.c)?, "today": clock::iso(cx.today()), "now": cx.now, "empty": empty, "todo": todo, "permits": permits, "jobs": jobs }))
}

fn pick(r: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().map(|k| (k.to_string(), r[*k].clone())).collect())
}

fn today(cx: &Cx, args: &Value) -> Rpc {
    let days = args["days"].as_i64().filter(|d| [7, 30, 90].contains(d)).unwrap_or(30);
    let open: Vec<Value> = rows(cx, "inspection", json!({ "status": "open" }))?.iter().map(|r| pick(r, &["id", "title", "place", "done", "total", "sample"])).collect();
    let jobs: Vec<Value> = jobs_now(cx)?.iter().map(|r| pick(r, &["id", "title", "place", "status", "stages", "sample"])).collect();
    Ok(json!({ "tiles": tiles(cx, days)?, "todo": todo(cx)?.into_iter().map(|t| t.row).collect::<Vec<_>>(), "open": open, "jobs": jobs }))
}

// ---------- the start ----------

fn state(cx: &Cx) -> Rpc {
    let c = cx.c;
    let mut nav: Map<String, Value> = ["inspections", "risks", "jobs", "permits", "actions"].iter().map(|k| (k.to_string(), json!({ "n": 0, "hot": 0 }))).collect();
    for t in todo(cx)? {
        let at = &mut nav[&format!("{}s", t.row["go"]["kind"].as_str().unwrap_or_default())];
        at["n"] = json!(at["n"].as_i64().unwrap_or(0) + 1);
        at["hot"] = json!(at["hot"].as_i64().unwrap_or(0) + i64::from(t.hot));
    }
    let kinds = ["action", "inspection", "job", "permit", "risk", "meeting"];
    let all: Vec<Rec> = kinds.iter().map(|k| store::all(c, k)).collect::<Out<Vec<_>>>()?.concat();
    let used = |key: &str| store::used(all.iter().map(|r| r.text(key).to_string()));
    let labels = store::used(all.iter().flat_map(|r| r.data["labels"].as_array().cloned().unwrap_or_default()).filter_map(|l| l.as_str().map(String::from)));
    let mut people = store::all(c, "person")?;
    people.sort_by_key(|p| p.title.to_lowercase());
    let people: Vec<Value> = people
        .iter()
        .map(|p| json!({ "id": p.id, "name": p.title, "dept": p.text("dept"), "hidden": p.data["hidden"] == true, "from": p.data["from"], "sample": p.sample }))
        .collect();
    let checklists: Vec<Value> =
        rows(cx, "checklist", json!({}))?.iter().map(|r| json!({ "id": r["id"], "name": r["title"], "items": r["items"], "approval": r["approval"], "sample": r["sample"] })).collect();
    let registers: Vec<Value> = store::all(c, "register")?.iter().map(|r| json!({ "id": r.id, "title": r.title, "archived": r.archived, "sample": r.sample })).collect();
    let prefs = store::prefs(c)?;
    let sample = db::count(c, "SELECT EXISTS (SELECT 1 FROM records WHERE sample = 1)", [])? > 0;
    let empty = db::count(c, NOTHING_YET, [])? > 0;
    Ok(json!({ "rev": db::rev(c)?, "today": clock::iso(cx.today()), "now": cx.now, "me": prefs["me"], "people": people, "places": used("place"), "equipment": used("equipment"),
        "labels": labels, "categories": used("category"), "zones": used("zone"), "crews": used("team"), "checklists": checklists, "registers": registers, "sample": sample, "empty": empty,
        "nav": nav, "types": permits::types(cx)?, "levels": prefs::levels(cx)?, "prefs": prefs, "lines": [] }))
}

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "state" => state(cx),
        "today" => today(cx, args),
        "glance" => glance(cx),
        _ => Err(not_found(method)),
    }
}

// ---------- notices ----------

/// Something that is told once. `each`: what is told, so that it is not told again.
struct Notice {
    each: Vec<String>,
    key: &'static str,
    vars: Value,
}

fn untold(cx: &Cx, key: &str) -> Out<bool> {
    Ok(db::count(cx.c, "SELECT count(*) FROM told WHERE key = ?1", [key])? == 0)
}

fn new_notices(cx: &Cx) -> Out<Vec<Notice>> {
    let mut out = vec![];
    let mut one = |mark: String, key: &'static str, vars: Value| -> Out<()> {
        if untold(cx, &mark)? {
            out.push(Notice { each: vec![mark], key, vars });
        }
        Ok(())
    };
    for p in rows(cx, "permit", json!({}))?.iter().filter(|p| p["sample"] != true) {
        let (id, end) = (&p["id"], &p["end"]);
        let vars = json!({ "title": labelled(p), "at": end.as_i64().map(|ms| clock::local(ms).format("%H:%M").to_string()) });
        if p["status"] == "expired" {
            one(format!("expired:{id}:{end}"), "notice.permit_expired", vars)?;
        } else if p["soon"] == true {
            one(format!("soon:{id}:{end}"), "notice.permit_soon", vars.clone())?;
        }
        if p["reading_late"] == true {
            let whole = permits::detail(cx, &json!({ "id": id }))?;
            one(format!("reading:{id}:{}", whole["next_reading"]), "notice.reading_late", json!({ "title": labelled(p), "label": whole["form"]["reading"]["label"] }))?;
        }
    }
    let day = clock::iso(cx.today());
    let mut daily = |name: &str, key: &'static str, rows: Vec<(String, String)>| -> Out<()> {
        let of_day = format!("{name}-day:{day}");
        let mut new = vec![];
        for (mark, title) in rows {
            if untold(cx, &mark)? {
                new.push((mark, title));
            }
        }
        if !new.is_empty() && untold(cx, &of_day)? {
            let vars = json!({ "n": new.len(), "title": new[0].1 });
            out.push(Notice { each: new.into_iter().map(|x| x.0).chain([of_day]).collect(), key, vars });
        }
        Ok(())
    };
    let due = rows(cx, "action", json!({}))?.iter().filter(|a| a["sample"] != true && a["due"] == day.as_str() && (a["status"] == "todo" || a["status"] == "doing")).map(|a| (format!("due:{}:{day}", a["id"]), labelled(a))).collect();
    daily("due", "notice.actions_due", due)?;
    let review = rows(cx, "risk", json!({}))?.iter().filter(|r| r["sample"] != true && r["review_due"] == true && r["status"] == "open").map(|r| (format!("review:{}:{}", r["id"], s(r, "next_review")), labelled(r))).collect();
    daily("review", "notice.risks_review", review)?;
    Ok(out)
}

/// What to show now. After the app was off, all of it is one notice.
fn take(cx: &Cx) -> Out<Vec<(&'static str, Value)>> {
    let last = db::setting(cx.c, LAST_LOOK)?.as_i64().unwrap_or(0);
    db::put_setting(cx.c, LAST_LOOK, &json!(cx.now))?;
    let new = new_notices(cx)?;
    for mark in new.iter().flat_map(|n| &n.each) {
        cx.c.execute("INSERT OR IGNORE INTO told (key, at) VALUES (?1, ?2)", params![mark, cx.now])?;
    }
    if new.len() > 1 && cx.now - last > AWAY {
        let titles: Vec<&str> = new.iter().filter_map(|n| n.vars["title"].as_str()).take(3).collect();
        return Ok(vec![("notice.while_away", json!({ "n": new.len(), "titles": titles.join(", ") }))]);
    }
    Ok(new.into_iter().map(|n| (n.key, n.vars)).collect())
}

/// What became due since the last look, once a minute.
pub fn notices(app: &App) -> Out<()> {
    let env = app.env();
    let mut told = vec![];
    app.write(|c| {
        told = take(&app::cx(c, &env, "")?)?;
        Ok(Value::Null)
    })?;
    for (key, vars) in told {
        app.host.notify(key, vars);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::This;
    use std::sync::Arc;

    const HOUR: i64 = 60 * MINUTE;

    fn open() -> Arc<App> {
        App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    /// What the minute at this moment tells.
    fn at(app: &App, now: i64) -> Vec<(&'static str, Value)> {
        let env = app.env();
        let mut out = vec![];
        app.write(|c| {
            out = take(&Cx { now, ..app::cx(c, &env, "")? })?;
            Ok(Value::Null)
        })
        .unwrap();
        out
    }

    fn keys(told: &[(&'static str, Value)]) -> Vec<&'static str> {
        told.iter().map(|t| t.0).collect()
    }

    /// A permit of two hours for work at sparks, issued at `now`.
    fn permit(app: &App, now: i64) {
        let env = app.env();
        let typed = |ms: i64, f: &str| clock::local(ms).format(f).to_string();
        app.write(|c| {
            let cx = Cx { now, ..app::cx(c, &env, "")? };
            let set = json!({ "type": "hot", "title": "용접", "holder": { "name": "김하나" }, "extra": { "watch": "이두리" }, "start": typed(now, "%Y-%m-%dT%H:%M"), "end": typed(now + 2 * HOUR, "%H:%M") });
            let p = app::with(&cx, "permit.save", &json!({ "set": set }))?["record"].clone();
            let done = app::with(&cx, "permit.issue", &json!({ "id": p["id"], "by": { "name": "박세찬" }, "checks": [true, true, true, true, true, true], "overlaps": [] }))?;
            assert_eq!(done["record"]["status"], "working", "{done}");
            Ok(Value::Null)
        })
        .unwrap();
    }

    #[test]
    fn each_thing_is_told_once_and_on_time() {
        let app = open();
        let now = clock::typed("2026-12-30T09:00").unwrap();
        permit(&app, now);
        let mut told = vec![];
        for minute in 0..=125 {
            told.extend(at(&app, now + minute * MINUTE).into_iter().map(|t| (minute, t.0)));
        }
        assert_eq!(told, [(60, "notice.permit_soon"), (61, "notice.reading_late"), (120, "notice.permit_expired")]);
    }

    #[test]
    fn after_a_pause_everything_is_one_notice() {
        let app = open();
        let now = clock::typed("2026-12-30T09:00").unwrap();
        at(&app, now);
        permit(&app, now);
        for title in ["하나", "둘"] {
            app.call("action.save", &json!({ "set": { "title": title, "due": "2026-12-30" } })).unwrap();
        }
        let told = at(&app, now + 5 * HOUR);
        assert_eq!((keys(&told), &told[0].1["n"]), (vec!["notice.while_away"], &json!(2)));
        assert_eq!(at(&app, now + 5 * HOUR + MINUTE), vec![]);
    }

    #[test]
    fn days_are_told_together_and_samples_never() {
        let app = open();
        let now = clock::typed("2026-12-30T09:00").unwrap();
        for title in ["하나", "둘"] {
            app.call("action.save", &json!({ "set": { "title": title, "due": "2026-12-30" } })).unwrap();
        }
        let told = at(&app, now);
        assert_eq!((keys(&told), &told[0].1["n"]), (vec!["notice.actions_due"], &json!(2)));
        assert_eq!(at(&app, now + MINUTE), vec![]);
        let app = open();
        app.call("sample.load", &json!({})).unwrap();
        assert_eq!(at(&app, plugin_kit::now_ms()), vec![]);
        assert_eq!(at(&app, plugin_kit::now_ms() + 5 * HOUR), vec![]);
    }

    #[test]
    fn rates_have_no_number_without_a_ground() {
        let app = open();
        let got = app.call("today", &json!({ "days": 7 })).unwrap();
        assert_eq!(got["tiles"], json!({ "pass": { "pct": null, "n": 0, "of": 0 }, "handled": { "pct": null, "n": 0, "of": 0 }, "permits": 0, "late": 0 }));
        assert_eq!((percent(1, 3), percent(4, 5), percent(0, 0)), (json!(33), json!(80), Value::Null));
        assert_eq!(app.call("state", &json!({})).unwrap()["empty"], true);
    }
}
