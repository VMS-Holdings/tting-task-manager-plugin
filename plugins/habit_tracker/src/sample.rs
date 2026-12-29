//! Made-up habits and five weeks of days, to look around with.
use crate::calc::Rec;
use crate::day::{Ctx, shift, weekday};
use crate::model::{Freq, Mark, Set};
use crate::rpc::{Rpc, user};
use crate::undo::Batch;
use crate::{db, habits, view};
use rusqlite::Connection;
use serde_json::json;

/// The oldest day written, in days before today.
const SPAN: i64 = 34;
const WORKDAYS: u8 = 0b001_1111;
const FRIDAY: u8 = 4;

pub fn load(c: &Connection, ctx: &Ctx) -> Rpc {
    if db::count(c, "SELECT count(*) FROM habits", [])? > 0 {
        return Err(user("error.sample_there"));
    }
    let today = ctx.today();
    let t = |key: &str| ctx.t(&format!("sample.{key}"), &[]);
    let start = shift(today, -SPAN);
    let plain = |key: &str, emoji: &str, slot: &str| Set { emoji: emoji.into(), slot: slot.into(), ..Set::plain(&t(key), start) };
    let counted = |set: Set, goal: i64, unit: &str, step: i64| Set { counts: true, goal: goal * 100, unit: unit.into(), step: step * 100, ..set };
    let mut batch = Batch::default();
    let ver = batch.ver(c)?;
    let mut put = |set: Set, day: &dyn Fn(i64) -> Option<(i64, Mark, String)>| {
        let id = habits::add(c, ctx, &mut batch, &set, true)?;
        for n in 0..=SPAN {
            if let Some((amount, mark, note)) = day(n) {
                batch.record(c, id, shift(today, -n), Some(&Rec { amount: amount * 100, goal: set.goal, mark, note, ver }))?;
            }
        }
        Ok::<(), crate::rpc::Fault>(())
    };
    let did = |amount: i64| Some((amount, Mark::None, String::new()));
    let missed = |key: &str| Some((0, Mark::Missed, t(key)));

    put(counted(plain("water", "💧", "any"), 8, "cups", 1), &|n| match n {
        0 => did(2),
        3 | 5 | 10 | 17 | 26 => did(6),
        9 | 19 => did(5),
        12 | 24 => did(7),
        31 => None,
        _ => did(8),
    })?;
    put(counted(plain("book", "📖", "evening"), 10, "pages", 10), &|n| match n {
        0 | 1 | 8 | 23 => None,
        14 => missed("note_late_1"),
        17 => missed("note_late_2"),
        30 => missed("note_late_3"),
        _ => did(10),
    })?;
    let fridays: Vec<i64> = (1..=SPAN).filter(|n| weekday(shift(today, -n)) == FRIDAY).collect();
    put(Set { freq: Freq::Days(WORKDAYS), ..plain("stretch", "🧘", "morning") }, &|n| match weekday(shift(today, -n)) {
        0..FRIDAY => did(1),
        FRIDAY => ["note_sleep_1", "note_sleep_2", "note_sleep_3"].iter().zip(&fridays).find(|x| *x.1 == n).and_then(|x| missed(x.0)),
        _ => None,
    })?;
    let this = ctx.week_of(today);
    put(Set { freq: Freq::Weekly(3), ..counted(plain("walk", "🚶", "afternoon"), 30, "min", 30) }, &|n| {
        let on = shift(today, -n);
        let first = ctx.week_of(on);
        let (at, weeks) = ((on - first).num_days(), (this - first).num_days() / 7);
        let walked = if weeks == 0 { at == 0 && n > 0 } else { matches!(at, 1 | 3 | 5) && (weeks, at) != (3, 3) };
        walked.then(|| did(30)).flatten()
    })?;
    put(Set { freq: Freq::Interval { n: 3, base: None }, start: shift(today, -33), ..plain("plant", "🌱", "any") }, &|n| (n > 0 && n % 3 == 0).then(|| did(1)).flatten())?;

    let text = t("text");
    if db::setting(c, "text")?.as_str().unwrap_or_default().is_empty() {
        db::put_setting(c, "text", &json!(text))?;
    }
    Ok(json!({ "text": text }))
}

pub fn clear(c: &Connection, ctx: &Ctx) -> Rpc {
    let (n, records) = view::samples(&habits::all(c)?);
    c.execute("DELETE FROM habits WHERE sample = 1", [])?;
    if db::setting(c, "text")? == json!(ctx.t("sample.text", &[])) {
        db::put_setting(c, "text", &json!(""))?;
    }
    db::bump(c)?;
    Ok(json!({ "habits": n, "records": records }))
}
