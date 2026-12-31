//! Experiences and dates other plugins ask for, and the jobs of the Resume plugin. A job is kept only when the person takes it.
use crate::app::App;
use crate::rpc::{Rpc, user};
use crate::store::{BODY_TOP, Done, NAME_TOP, PERIOD_TOP, Store, list};
use crate::{day, db};
use serde_json::{Value, json};
use std::time::Duration;

pub const PLUGIN: &str = "resume";
const TOOL: &str = "resume_own_careers";
const ME: &str = "job_applications";
/// The words the app refuses with.
const NOT_THERE: [&str; 4] = ["is not running", "requires.plugins", "is not in range", "does not provide"];
const KEY: &str = "careers";

pub fn experiences(s: &Store) -> Rpc {
    let own = s.experiences()?.into_iter().filter(|e| !e.sample);
    Ok(json!({ "experiences": own.map(|e| json!({ "id": e.id.to_string(), "title": e.title, "period": e.period, "body": e.body, "from": e.from() })).collect::<Vec<_>>() }))
}

pub fn dates(s: &Store) -> Rpc {
    let cards: Vec<_> = s.cards()?.into_iter().filter(|c| !c.sample && !c.over()).collect();
    let row = |id: String, kind: &str, company: &str, title: Option<&str>, date: &str, time: Option<&str>| {
        json!({ "id": id, "kind": kind, "company": company, "title": title, "date": date, "time": time })
    };
    let deadlines = cards.iter().filter(|c| c.stage == "writing" && c.deadline_kind == "date");
    let mut dates: Vec<Value> =
        deadlines.filter_map(|c| Some(row(format!("card-{}", c.id), "deadline", &c.company, None, c.deadline_date.as_deref()?, c.deadline_time.as_deref()))).collect();
    for e in s.events(None)? {
        if let Some(c) = cards.iter().find(|c| c.id == e.card_id) {
            dates.push(row(format!("event-{}", e.id), &e.kind, &c.company, Some(&e.title), &e.date, e.time.as_deref()));
        }
    }
    Ok(json!({ "dates": dates }))
}

fn clip(text: &str, top: usize) -> (String, bool) {
    (text.chars().take(top).collect::<String>().trim_end().into(), text.chars().count() > top)
}

/// A job as an experience. `cut`: not all of it fits.
fn as_experience(job: &Value, now: &str) -> Option<Value> {
    let word = |k: &str| job[k].as_str().unwrap_or_default().trim();
    let joined = |parts: [&str; 2], by: &str| parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(by);
    let date = |k: &str| if word(k) == "now" { now } else { word(k) };
    let whole = joined([word("company"), word("role")], " · ");
    if word("id").is_empty() || whole.is_empty() || job["from"]["plugin"] == ME {
        return None;
    }
    let (title, title_cut) = clip(&whole, NAME_TOP);
    let (period, period_cut) = clip(&joined([date("start"), date("end")], " - "), PERIOD_TOP);
    let mut body = String::new();
    let mut left_out = false;
    for line in list(job, "did").iter().filter_map(Value::as_str).filter(|d| !d.trim().is_empty()) {
        if body.chars().count() + line.chars().count() >= BODY_TOP {
            left_out = true;
            break;
        }
        body = joined([&body, line], "\n");
    }
    if body.is_empty() {
        body = whole;
    }
    Some(json!({ "id": word("id"), "title": title, "period": period, "body": body, "cut": title_cut || period_cut || left_out }))
}

fn rows(answer: &Value, now: &str) -> Vec<Value> {
    list(answer, "careers").iter().filter_map(|job| as_experience(job, now)).collect()
}

/// Null when there is nothing to take. `read_on` is there only when an earlier answer stands in for one that did not come.
pub fn careers(app: &App) -> Rpc {
    // A tool answers with a sentence and, in `result`, what was asked for.
    let answer = app.host.plugin(PLUGIN, TOOL, json!({}), Duration::from_secs(5)).map(|mut v| v["result"].take());
    let c = app.db()?;
    let (seen, read_on) = match answer {
        Ok(v) => {
            db::put_setting(&c, KEY, &json!({ "careers": v["careers"], "read_on": day::write(app.now().date()) }))?;
            (v, Value::Null)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::forget(&c, KEY)?;
            return Ok(Value::Null);
        }
        Err(e) => {
            eprintln!("{PLUGIN} not read: {e}");
            let kept = db::setting(&c, KEY)?;
            let on = kept["read_on"].clone();
            (kept, on)
        }
    };
    let rows = rows(&seen, &app.now_word());
    Ok(if rows.is_empty() { Value::Null } else { json!({ "rows": rows, "read_on": read_on }) })
}

pub fn take(s: &Store, now: &str, ids: &[Value]) -> Done<Vec<i64>> {
    let kept = rows(&db::setting(s.c, KEY)?, now);
    let mut picked = vec![];
    for id in ids {
        let row = kept.iter().find(|r| r["id"] == *id).ok_or_else(|| user("error.take"))?;
        if picked.contains(row) || s.taken(PLUGIN, row["id"].as_str().unwrap_or_default())? {
            return Err(user("error.take").into());
        }
        picked.push(row.clone());
    }
    let made = s.add_experiences(&picked)?;
    for (id, row) in made.iter().zip(&picked) {
        s.mark_from(*id, PLUGIN, row["id"].as_str().unwrap_or_default())?;
    }
    Ok(made)
}
