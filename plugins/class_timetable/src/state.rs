//! Everything the screen shows, in one answer. The screen works nothing out itself.
use crate::app::App;
use crate::form::over;
use crate::item::{self, Item};
use crate::rpc::Rpc;
use crate::semester::Semester;
use crate::{course, day, db, draft, semester, week};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde_json::{Value, json};

const UPCOMING: usize = 5;

/// What comes next: what is late first. What has no deadline or is over is not in it.
pub fn upcoming(sorted: &[Item], now: &day::Now) -> Vec<i64> {
    sorted.iter().filter(|i| !["undated", "ended"].contains(&i.group(now))).map(|i| i.id).take(UPCOMING).collect()
}

pub fn state(app: &App, c: &Connection, args: &Value) -> Rpc {
    let now = app.now();
    // One moment of the file, though it is read in several steps.
    let c = Transaction::new_unchecked(c, TransactionBehavior::Deferred)?;
    let drafts = draft::list(&c)?;
    let (open, past): (Vec<_>, Vec<_>) = drafts.iter().partition(|d| d.open());
    let semesters = semester::list(&c)?.iter().map(|s| s.json(&c)).collect::<Result<Vec<_>, _>>()?;
    let base = json!({
        "rev": db::rev(&c)?, "today": day::write(now.day), "time": day::write_time(now.secs / 60), "semester": null, "semesters": semesters,
        "new_semester": Semester::usual(now.day).fields(), "courses": [], "credits": 0, "items": [], "week": null, "now_class": null, "next_class": null,
        "today_classes": [], "upcoming": [], "sample_text": null, "sample_hint": false,
        "drafts": open.iter().map(|d| d.json(&c)).collect::<Result<Vec<_>, _>>()?, "past": past.iter().map(|d| d.past(&c)).collect::<Result<Vec<_>, _>>()?,
        "ready": open.iter().filter(|d| d.state == "ready").count(),
    });
    let Some(s) = semester::chosen(&c)? else { return Ok(base) };
    let courses = course::list(&c, s.id)?;
    let mut items = item::list(&c, s.id)?;
    item::sort(&mut items, &now);
    let preps = item::preps(&items);
    let shown = args["week"].as_str().and_then(day::read).unwrap_or(now.day);
    let e = app.env();
    let read = |sql: &str| db::count(&c, sql, [s.id]);
    let sample_text = s.sample && read("SELECT count(*) FROM drafts WHERE semester = ?1 AND sample = 1")? == 0;
    Ok(over(
        base,
        &json!({
            "semester": s.json(&c)?, "courses": courses.iter().map(|x| x.json(&c)).collect::<Result<Vec<_>, _>>()?, "credits": course::credits(&courses),
            "items": items.iter().map(|i| i.json(&now, preps.get(&i.id).copied().unwrap_or(0))).collect::<Vec<_>>(),
            "week": week::week(&s, &courses, &items, shown, &now), "now_class": week::now_class(&s, &courses, &now), "next_class": week::next_class(&s, &courses, &now),
            "today_classes": week::today(&s, &courses, &now), "upcoming": upcoming(&items, &now),
            "sample_text": sample_text.then(|| e.texts.t(&e.lang, "sample.text", &[])),
            "sample_hint": s.sample && read("SELECT count(*) FROM drafts WHERE semester = ?1")? == 0,
        }),
    ))
}
