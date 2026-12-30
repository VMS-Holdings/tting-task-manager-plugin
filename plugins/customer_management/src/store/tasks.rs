//! To-dos: what is due, what repeats, and which come next.
use super::acts::{VISIBLE, page};
use super::work::{self, Table::Activities};
use super::{Res, Work, act_change, ids_of, int};
use crate::cx::{self, Cx, How, day_of, iso, moment, months_on};
use chrono::{Datelike, Duration, NaiveDate};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

const SHOWN: i64 = 200;
const LAST_YEAR: i32 = 2200;

/// Words of the seven languages. Those of Latin letters count only as whole words.
const CALL: &[&str] = &[
    "call",
    "phone",
    "전화",
    "통화",
    "電話",
    "电话",
    "通话",
    "llamar",
    "llamada",
    "appeler",
    "appel",
    "téléphoner",
    "ligar",
    "ligação",
    "telefonar",
];
const EMAIL: &[&str] = &["email", "e-mail", "mail", "이메일", "메일", "メール", "邮件", "电子邮件", "correo", "courriel"];

/// Without a time it is late when the day is over.
pub fn is_late(due: &str, time: Option<&str>, now: i64) -> bool {
    let Some(day) = cx::day(due) else { return false };
    match time.and_then(cx::time) {
        Some(time) => moment(day, time) < now,
        None => day < day_of(now),
    }
}

/// The kind of to-do a title speaks of: the first word that says so.
pub fn guess_task_type(title: &str) -> &'static str {
    let title = title.to_lowercase();
    let first = |words: &[&str]| words.iter().filter_map(|w| place(&title, w)).min();
    match (first(CALL), first(EMAIL)) {
        (Some(call), Some(mail)) => {
            if mail < call {
                "email"
            } else {
                "call"
            }
        }
        (Some(_), None) => "call",
        (None, Some(_)) => "email",
        _ => "todo",
    }
}

fn place(title: &str, word: &str) -> Option<usize> {
    let latin = |c: char| c.is_alphabetic() && (c as u32) < 0x250;
    title.match_indices(word).map(|m| m.0).find(|at| {
        let (before, after) = (title[..*at].chars().next_back(), title[at + word.len()..].chars().next());
        !word.chars().all(|c| latin(c) || c == '-') || !(before.is_some_and(latin) || after.is_some_and(latin))
    })
}

struct Task {
    id: i64,
    due: Option<String>,
    time: Option<String>,
    done_at: Option<i64>,
}

impl Task {
    fn is_in(&self, tab: &str, today: &str, now: i64) -> bool {
        let late = self.due.as_deref().is_some_and(|d| is_late(d, self.time.as_deref(), now));
        match (tab, self.done_at) {
            ("done", done) => done.is_some(),
            (_, Some(_)) => false,
            ("late", _) => late,
            ("today", _) => !late && self.due.as_deref() == Some(today),
            ("coming", _) => self.due.as_deref().is_some_and(|d| d > today),
            _ => true,
        }
    }
}

fn all(c: &Connection) -> Out<Vec<Task>> {
    // Tasks without a day come last, and on one day those without a time.
    let sql = format!("SELECT a.id, a.due, a.due_time, a.done_at FROM activities a WHERE a.type = 'task' AND {VISIBLE}
        ORDER BY a.done_at DESC, a.due IS NULL, a.due, a.due_time IS NULL, a.due_time, CASE a.priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 WHEN 'low' THEN 2 ELSE 3 END, a.id");
    Ok(db::all(c, &sql, [], |r| Ok(Task { id: r.get(0)?, due: r.get(1)?, time: r.get(2)?, done_at: r.get(3)? }))?)
}

pub fn counts(cx: &Cx, c: &Connection) -> Out<Value> {
    Ok(count(cx, &all(c)?))
}

fn count(cx: &Cx, tasks: &[Task]) -> Value {
    let today = iso(cx.today());
    let of = |tab: &str| tasks.iter().filter(|t| t.is_in(tab, &today, cx.now)).count();
    json!({ "all": of("all"), "today": of("today"), "late": of("late"), "coming": of("coming"), "done": of("done") })
}

pub fn tasks(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let (all, today, tab) = (all(c)?, iso(cx.today()), s(a, "tab"));
    let ids = all.iter().filter(|t| t.is_in(&tab, &today, cx.now)).map(|t| t.id).collect();
    let limit = int(&a["limit"]).unwrap_or(SHOWN).clamp(0, 5_000) as usize;
    let (_, rows) = page(cx, c, ids, &s(a, "q"), limit, None)?;
    Ok(json!({ "counts": count(cx, &all), "rows": rows }))
}

pub fn done(w: &Work, a: &Value) -> Res<Value> {
    let on = a["done"] != false;
    let (mut n, mut next) = (0, vec![]);
    for id in ids_of(&a["ids"]) {
        let act = act_change::live(w, id)?;
        if act["type"] != "task" || act["done_at"].is_null() != on {
            continue;
        }
        act_change::write(w, id, "done_at", &if on { json!(w.cx.now) } else { Value::Null })?;
        n += 1;
        if on {
            next.extend(add_next(w, id)?);
        }
    }
    Ok(json!({ "n": n, "next": next, "batch": w.batch }))
}

/// The day of the `n`th time, counted from the first so that the 31st does not settle on the 28th.
fn nth(first: NaiveDate, every: i64, unit: &str, n: i64) -> Option<NaiveDate> {
    let steps = every.checked_mul(n)?;
    let months = |m: i64| u32::try_from(m).ok().map(|m| months_on(first, m));
    let day = match unit {
        "day" => first.checked_add_signed(Duration::try_days(steps)?),
        "week" => first.checked_add_signed(Duration::try_weeks(steps)?),
        "month" => months(steps),
        _ => months(steps * 12),
    };
    day.filter(|d| d.year() <= LAST_YEAR)
}

/// The next of a series, unless there is a later one already: today or after, however many were missed.
pub fn add_next(w: &Work, id: i64) -> Out<Option<i64>> {
    let row = work::row(w.c, (Activities, id, 0))?;
    let text = |k: &str| row[k].as_str().unwrap_or_default();
    let (Some(first), Some(every), Some(n)) = (cx::day(text("series_first")), int(&row["repeat_every"]), int(&row["series_n"])) else {
        return Ok(None);
    };
    if text("series").is_empty() || db::count(w.c, "SELECT max(series_n) FROM activities WHERE series = ?1", [text("series")])? > n {
        return Ok(None);
    }
    let today = w.cx.today();
    let next = (n + 1..).map_while(|k| Some((k, nth(first, every, text("repeat_unit"), k)?))).find(|(_, d)| *d >= today);
    let Some((k, due)) = next else { return Ok(None) };
    let mut cols = super::object(&row);
    ["id", "batch", "done_at", "deleted_at", "reminded_at"].iter().for_each(|k| drop(cols.remove(*k)));
    cols.extend([
        ("due".to_string(), json!(iso(due))),
        ("series_n".into(), json!(k)),
        ("at".into(), json!(w.cx.now)),
        ("created_at".into(), json!(w.cx.now)),
    ]);
    let new = act_change::insert(w, &cols)?;
    for record in db::all(w.c, "SELECT record FROM activity_links WHERE activity = ?1", [id], |r| r.get::<_, i64>(0))? {
        act_change::tie(w, new, record, false)?;
    }
    Ok(Some(new))
}

/// Has the series gone on after this one?
pub fn is_followed(c: &Connection, id: i64) -> Out<bool> {
    let sql = "SELECT count(*) FROM activities a JOIN activities b ON b.series = a.series AND b.series_n > a.series_n WHERE a.id = ?1";
    Ok(db::count(c, sql, [id])? > 0)
}

/// A task that gets another day or rhythm starts a series of its own. The ones before it no longer bring up a next.
pub fn leave_series(w: &Work, id: i64) -> Out<()> {
    let sql = "SELECT id FROM activities WHERE series = (SELECT series FROM activities WHERE id = ?1) AND id <> ?1";
    for other in db::all(w.c, sql, [id], |r| r.get::<_, i64>(0))? {
        act_change::write(w, other, "series", &Value::Null)?;
    }
    Ok(())
}

fn overdue(cx: &Cx, c: &Connection) -> Out<Vec<i64>> {
    let sql = format!(
        "SELECT a.id FROM activities a WHERE a.series IS NOT NULL AND a.done_at IS NULL AND a.due < ?1 AND {VISIBLE}
         AND NOT EXISTS (SELECT 1 FROM activities b WHERE b.series = a.series AND b.series_n > a.series_n)"
    );
    Ok(db::all(c, &sql, [iso(cx.today())], |r| r.get(0))?)
}

/// Brings up the next of each series whose day has passed. Whether anything changed. Works in the caller's transaction, or in one of its own.
pub fn roll(cx: &Cx, c: &Connection) -> Out<bool> {
    if overdue(cx, c)?.is_empty() {
        return Ok(false);
    }
    let auto = Cx { env: cx.env.clone(), now: cx.now, how: How::Auto };
    super::boot::alone(c, || {
        let w = Work::new(&auto, c, &Value::Null, false);
        let mut any = false;
        for id in overdue(cx, c)? {
            any |= add_next(&w, id)?.is_some();
        }
        Ok(any)
    })
}
