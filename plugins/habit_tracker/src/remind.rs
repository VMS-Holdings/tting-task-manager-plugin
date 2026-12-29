//! One notice of the app for the habits whose time has come. Each time of a day is told once.
use crate::app::App;
use crate::rpc::Out;
use crate::{day, db, habits};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

const EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Minutes after its time that a notice still helps.
const LATE: i64 = 60;

/// Looks now and every minute, however often the app starts the plugin.
pub fn start(app: &Arc<App>) {
    if app.reminding.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        loop {
            match check(&app) {
                Ok(Some((key, vars))) => app.host.notify(key, vars),
                Ok(None) => {}
                Err(e) => eprintln!("notice: {}", e.1),
            }
            thread::sleep(EVERY);
        }
    });
}

fn minute(time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
}

/// The notice to show now. What it tells is marked as told.
pub fn check(app: &App) -> Out<Option<(&'static str, Value)>> {
    let mut c = app.db()?;
    let ctx = app.ctx(&c)?;
    let due = |time: &String| minute(time).is_some_and(|m| (0..=LATE).contains(&(ctx.minute() - m)));
    let today = day::write(ctx.today());
    // Most minutes have nothing to tell, so look before taking the database for writing.
    let any = db::all(&c, "SELECT reminders FROM habits WHERE archived = 0 AND sample = 0 AND reminders <> '[]'", [], |r| r.get::<_, String>(0))?;
    if !any.iter().filter_map(|r| serde_json::from_str::<Vec<String>>(r).ok()).flatten().any(|t| due(&t)) {
        return Ok(None);
    }
    let tx = c.transaction()?;
    tx.execute("DELETE FROM told WHERE day < ?1", [&today])?;
    let told = db::all(&tx, "SELECT habit_id, time FROM told WHERE day = ?1", [&today], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut names: Vec<String> = vec![];
    for k in habits::active(&tx)?.into_iter().filter(|k| !k.habit.sample && k.life.waiting(&ctx)) {
        let times: Vec<&String> = k.habit.set.reminders.iter().filter(|t| due(t) && !told.contains(&(k.habit.id, t.to_string()))).collect();
        for time in &times {
            tx.execute("INSERT INTO told (habit_id, day, time) VALUES (?1, ?2, ?3)", (k.habit.id, &today, time))?;
        }
        if !times.is_empty() {
            names.push(k.habit.set.name.clone());
        }
    }
    tx.commit()?;
    let Some(first) = names.first() else { return Ok(None) };
    let others = names.len() - 1;
    Ok(Some((if others == 0 { "notice.one" } else { "notice.many" }, json!({ "name": first, "n": others }))))
}
