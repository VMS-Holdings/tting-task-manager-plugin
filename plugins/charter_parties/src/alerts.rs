//! Tells the person once a day what is near, while the app is open.
use crate::due::{self, Due};
use crate::store::{self, All};
use crate::{clock, view};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

/// Nothing is told before this, in minutes of the day.
const MORNING: i64 = 8 * 60;
const SINGLE: usize = 3;
const YEAR_MS: i64 = 400 * 86_400_000;

/// How many days before its day something is told, besides on the day.
fn before(d: &Due, settings: &Value) -> i64 {
    let days = |key: &str| settings[key].as_i64().unwrap_or(0);
    let start = d.start.as_deref().and_then(clock::day).zip(clock::day(&d.date)).map(|(a, b)| (b - a).num_days());
    match d.kind {
        "hire" => days("hire_days"),
        "option" => d.remind.unwrap_or_else(|| days("option_days")),
        "laycan" => days("end_days"),
        "notice" => days("notice_days"),
        _ => start.unwrap_or_else(|| days("notice_days")),
    }
}

fn who(all: &All, d: &Due) -> String {
    let r = d.contract.and_then(|id| all.get(id));
    r.map(|r| [view::title(&r.kind, &r.doc), r.no.clone()].into_iter().find(|w| !w.is_empty()).unwrap_or_default()).unwrap_or_default()
}

/// What to tell now, each as a text key and its values. Whatever this gives is not given again.
pub fn now(app: &App) -> Out<Vec<(&'static str, Value)>> {
    if clock::minute_of_day() < MORNING {
        return Ok(vec![]);
    }
    let c = app.db()?;
    let today = clock::show_day(clock::today());
    let last: Option<String> = db::one(&c, "SELECT max(substr(key, 5)) FROM told WHERE key LIKE 'day:%'", [], |r| r.get(0))?.flatten();
    if last.as_deref().is_some_and(|l| l >= today.as_str()) {
        return Ok(vec![]);
    }
    let all = store::all(app)?;
    let dues = due::all(app, &all);
    // Days since the last time, when the app was closed.
    let gap = last.as_deref().and_then(clock::day).map_or(0, |l| (clock::today() - l).num_days() - 1).max(0);
    let (mut fresh, mut missed): (Vec<(String, &Due)>, Vec<String>) = (vec![], vec![]);
    if all.settings["notify"] != false {
        for d in dues.iter().filter(|d| !d.contract.and_then(|id| all.get(id)).is_some_and(|r| r.sample)) {
            let ahead = before(d, &all.settings);
            // Nearest first: a deadline of today does not also count as one that was missed.
            let days = if ahead > 0 { vec![0, ahead] } else { vec![0] };
            if let Some(n) = days.iter().find(|n| d.left == **n) {
                fresh.push((format!("{}:{}:{n}", d.key, d.date), d));
            } else if let Some(n) = days.iter().find(|n| d.left < **n && **n - d.left <= gap) {
                missed.push(format!("{}:{}:{n}", d.key, d.date));
            }
        }
    }
    let new = |key: &String| db::count(&c, "SELECT count(*) FROM told WHERE key = ?1", [key]).unwrap_or(0) == 0;
    fresh.retain(|x| new(&x.0));
    missed.retain(new);
    let mut out = vec![];
    if !missed.is_empty() {
        out.push(("notice.missed", json!({ "n": missed.len().to_string() })));
    }
    if fresh.len() > SINGLE {
        out.push(("notice.many", json!({ "n": fresh.len().to_string() })));
    } else {
        out.extend(fresh.iter().map(|(_, d)| {
            let what = due::said(|k, v| app.t(k, v), d);
            let who = who(&all, d);
            if who.is_empty() { ("notice.alone", json!({ "what": what })) } else { ("notice.due", json!({ "what": what, "who": who })) }
        }));
    }
    drop(c);
    let keys: Vec<String> = fresh.into_iter().map(|x| x.0).chain(missed).chain([format!("day:{today}")]).collect();
    app.write(|c| {
        for k in &keys {
            c.execute("INSERT INTO told (key, at) VALUES (?1, ?2) ON CONFLICT (key) DO NOTHING", params![k, now_ms()])?;
        }
        c.execute("DELETE FROM told WHERE at < ?1", [now_ms() - YEAR_MS])?;
        Ok(Value::Null)
    })?;
    Ok(out)
}

/// The signal that comes every minute.
pub fn tick(app: &App) {
    match now(app) {
        Ok(all) => all.into_iter().for_each(|(key, vars)| app.host.notify(key, vars)),
        Err(e) => eprintln!("alerts: {}", e.1),
    }
}
