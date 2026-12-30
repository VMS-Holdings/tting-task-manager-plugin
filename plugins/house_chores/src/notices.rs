//! Tells people about their tasks at the times they chose. The app calls once a minute while it runs.
use crate::house::Desk;
use crate::rpc::Out;
use crate::schedule::{Line, left};
use crate::time::{clock_of, read_clock};
use rusqlite::params;
use serde_json::{Value, json};

/// A time missed by this many minutes or more is let go for the day.
const LATEST: i64 = 60;

/// What to tell now, one notice for each person. It is written down as told.
pub fn due(d: &Desk) -> Out<Vec<(&'static str, Value)>> {
    let house = d.house()?;
    let now = clock_of(d.now);
    let is_time = |at: &Option<String>| at.as_deref().and_then(read_clock).is_some_and(|t| (0..LATEST).contains(&(now - t).num_minutes()) && t <= now);
    let rows: Vec<Line> = left(d.c, &house, house.today)?.into_iter().filter(|l| house.task(l.task).is_some_and(|t| t.wait.is_none())).collect();
    let mut out = vec![];
    for m in &house.members {
        let own: Vec<&Line> = rows.iter().filter(|l| l.member == m.id).collect();
        let timed: Vec<&&Line> = own.iter().filter(|l| l.reminded != Some(house.today) && is_time(&l.remind)).collect();
        for l in &timed {
            d.c.execute("UPDATE plan SET reminded = ?2 WHERE id = ?1", params![l.id, house.today.to_string()])?;
        }
        if !own.is_empty() && m.alarmed != Some(house.today) && is_time(&m.alarm) {
            d.c.execute("UPDATE members SET alarmed = ?2 WHERE id = ?1", params![m.id, house.today.to_string()])?;
            out.push(("notice.daily", json!({ "name": m.name, "count": own.len() })));
            continue;
        }
        match timed.as_slice() {
            [] => {}
            [l] => out.push(("notice.task", json!({ "name": m.name, "task": house.task(l.task).map(|t| &t.name) }))),
            many => out.push(("notice.tasks", json!({ "name": m.name, "count": many.len() }))),
        }
    }
    Ok(out)
}
