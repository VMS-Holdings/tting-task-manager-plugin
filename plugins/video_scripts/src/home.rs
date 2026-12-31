//! What the menu, the widgets and other plugins ask for.
use crate::common::{LANGUAGES, wrong};
use crate::{channels, common, count, jobs, scripts, templates, texts, voices};
use chrono::{Local, TimeZone};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};

const LONG: [i64; 10] = [180, 300, 480, 600, 720, 960, 1_200, 1_800, 2_700, 3_600];
const SHORT: [i64; 4] = [15, 30, 45, 60];
const RECENT: i64 = 30;
const NEXT: i64 = 12;
const WRITTEN: i64 = 100;
const TOPIC: usize = 200;
/// The setting that keeps how the screen was left.
const PREFS: &str = "prefs";

pub fn state(app: &App) -> Rpc {
    let c = app.db()?;
    let picked = channels::picked(&c)?;
    let channel = picked.map(|id| channels::get(&c, id)).transpose()?;
    let names: Vec<Value> = channels::names(&c)?.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
    let recent = picked.map_or(Ok(vec![]), |id| scripts::recent(&c, id, RECENT))?;
    let voices: Vec<Value> = picked.map_or(Ok(vec![]), |id| voices::rows(&c, id))?.iter().map(|v| json!({ "id": v["id"], "name": v["name"], "is_default": v["is_default"] })).collect();
    let lengths = |all: &[i64]| all.iter().map(|n| json!({ "seconds": n, "time": common::time(app, *n) })).collect::<Vec<_>>();
    let prefs = db::setting(&c, PREFS)?;
    Ok(json!({ "rev": db::rev(&c)?, "sample": crate::sample::there(&c)?, "channel": channel, "channels": names, "recent": recent,
        "templates": templates::all(app, &c)?.iter().map(templates::Template::row).collect::<Vec<_>>(), "voices": voices, "languages": LANGUAGES,
        "lengths": { "long": lengths(&LONG), "short": lengths(&SHORT) }, "prefs": if prefs.is_object() { prefs } else { json!({}) } }))
}

/// How the screen was left. It is no change of the data, so nobody is told.
pub fn save_pref(app: &App, args: &Value) -> Rpc {
    let (key, v) = (args["key"].as_str().unwrap_or_default(), &args["value"]);
    let within = |v: &Value, least: f64, most: f64| v.as_f64().is_some_and(|n| (least..=most).contains(&n));
    let fits = match key {
        "folded" | "swipe_auto" => v.is_boolean(),
        "ideas_view" => ["grid", "table", "board"].iter().any(|x| v == x),
        "ideas_sort" => ["added", "oldest", "updated", "times", "title"].iter().any(|x| v == x),
        "deck_hidden" => v.is_i64(),
        "talk_width" => within(v, 20.0, 80.0),
        "export" => v["format"].as_str().is_some_and(|f| f.len() <= 20) && v["headings"].is_boolean(),
        "prompter" => within(&v["size"], 32.0, 96.0) && within(&v["speed"], 0.5, 2.0),
        _ => return Err(wrong(format!("there is no preference `{key}`"))),
    };
    if !fits {
        return Err(wrong(format!("`value` does not fit `{key}`")));
    }
    app.write(|c| {
        let kept = db::setting(c, PREFS)?;
        let mut kept = if kept.is_object() { kept } else { json!({}) };
        kept[key] = v.clone();
        db::put_setting(c, PREFS, &kept)?;
        Ok(json!({}))
    })
}

pub fn widget(app: &App) -> Rpc {
    let c = app.db()?;
    let names = channels::names(&c)?;
    let name = |id: i64| names.iter().find(|n| n.0 == id).map(|n| n.1.clone()).unwrap_or_default();
    let writing = db::one(&c, "SELECT id FROM scripts ORDER BY updated DESC, id DESC LIMIT 1", [], |r| r.get::<_, i64>(0))?
        .map(|id| -> Rpc {
            let s = scripts::row(app, &c, id)?;
            let (now, target) = (s["measure"]["seconds"].as_f64().unwrap_or(0.0), s["target"]["seconds"].as_f64().unwrap_or(1.0));
            let job = jobs::brief(&c, id)?.filter(|j| j["state"] == "running" || j["state"] == "waiting").map(|j| json!({ "state": j["state"], "percent": j["percent"] }));
            Ok(json!({ "id": id, "title": s["title"], "channel": name(s["channel"].as_i64().unwrap_or_default()), "stage": s["stage"], "length": s["measure"]["time"],
                "target": s["target"]["time"], "part": ((now / target).min(1.0) * 100.0).round() / 100.0, "job": job }))
        })
        .transpose()?;
    let count = |status: &str| db::count(&c, "SELECT count(*) FROM ideas WHERE status = ?1", [status]);
    let rows = db::all(&c, "SELECT id, title, channel FROM ideas WHERE status = 'considering' ORDER BY updated DESC, id DESC LIMIT ?1", [NEXT], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "channel": name(r.get(2)?) }))
    })?;
    Ok(json!({ "rev": db::rev(&c)?, "many": names.len() > 1, "writing": writing, "next": { "new": count("new")?, "considering": count("considering")?, "rows": rows } }))
}

/// Scripts that have a text, for another plugin: no sample, and nothing of the text itself.
pub fn written(app: &App) -> Out<(Vec<Value>, bool)> {
    let c = app.db()?;
    let sql = "SELECT id FROM scripts WHERE NOT sample AND EXISTS (SELECT 1 FROM versions v WHERE v.script = scripts.id AND v.side = 'script' AND trim(v.text) <> ''
        AND v.n = (SELECT max(n) FROM versions w WHERE w.script = scripts.id AND w.side = 'script')) ORDER BY updated DESC, id DESC LIMIT ?1";
    let ids: Vec<i64> = db::all(&c, sql, [WRITTEN + 1], |r| r.get(0))?;
    let more = ids.len() as i64 > WRITTEN;
    let one = |id: &i64| {
        let s = scripts::load(&c, *id)?;
        let seconds = count::seconds(count::count(&texts::top(&c, *id, "script")?.text, &s.language), &s.language);
        let day = Local.timestamp_millis_opt(s.updated).single().map(|t| t.format("%Y-%m-%d").to_string());
        Ok(json!({ "id": id.to_string(), "title": s.title, "topic": common::clip(&s.topic, TOPIC), "language": s.language, "seconds": seconds, "updated": day }))
    };
    Ok((ids.iter().take(WRITTEN as usize).map(one).collect::<Out<_>>()?, more))
}
