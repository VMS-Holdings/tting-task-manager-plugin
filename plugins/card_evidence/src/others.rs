//! What two other plugins know: who works here, and the names of projects. Neither has to be there.
use crate::dates;
use plugin_kit::App;
use plugin_kit::db::{all, put_setting, setting};
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::serde_json::{Value, json};

const MOST: usize = 5000;

fn people(app: &App) -> Rpc {
    let today = dates::iso(dates::today());
    match app
        .host
        .plugin("hr_records", "hr_records_own_staff", json!({}))
    {
        Ok(answer) => {
            let of = |p: &Value| {
                let name = s(p, "name");
                (!name.is_empty()).then(|| json!({ "id": p["id"].as_str().map_or_else(|| p["id"].to_string(), String::from), "name": name, "dept": s(p, "dept"), "left": p["left"].as_str() }))
            };
            let list: Vec<Value> = answer["result"]["people"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(of)
                .take(MOST)
                .collect();
            put_setting(&app.db()?, "staff", &json!({ "list": list, "from": today }))?;
            Ok(json!({ "list": list, "from": today, "live": true }))
        }
        // It is there and slow: what it said the last time is better than nothing.
        Err(e) if e.contains("timed out") => {
            let kept = setting(&app.db()?, "staff")?;
            let list = if kept["list"].is_array() {
                kept["list"].clone()
            } else {
                json!([])
            };
            Ok(json!({ "list": list, "from": kept["from"], "live": false }))
        }
        Err(_) => Ok(json!({ "list": [], "from": null, "live": false })),
    }
}

fn projects(app: &App) -> Vec<String> {
    let day = |n: i64| dates::iso(dates::plus(dates::today(), n));
    let answer = app
        .host
        .plugin(
            "local_subsidy_settlement",
            "local_subsidy_settlement_dates",
            json!({ "from": day(-365), "to": day(365) }),
        )
        .unwrap_or_default();
    let mut out: Vec<String> = vec![];
    for name in answer["result"]["dates"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| s(d, "title"))
    {
        if !name.is_empty() && name.chars().count() <= 60 && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Both are asked at once, so that two slow ones cost the time of one.
pub fn outside(app: &App) -> Rpc {
    let (people, mut names) = std::thread::scope(|s| {
        let names = s.spawn(|| projects(app));
        (people(app), names.join().unwrap_or_default())
    });
    let ours = all(&app.db()?, "SELECT name FROM projects", [], |r| {
        r.get::<_, String>(0)
    })?;
    names.retain(|n| !ours.contains(n));
    Ok(json!({ "people": people?, "projects": names }))
}
