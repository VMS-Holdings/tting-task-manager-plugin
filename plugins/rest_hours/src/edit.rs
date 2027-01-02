//! Everything the screen and the tools change. Each function runs inside one transaction of the caller (`App::write`).
use crate::app::{App, batch};
use crate::calc::{self, Rule, Spans};
use crate::db::{self, all, count, one};
use crate::rpc::{Out, Rpc, s, user};
use crate::sample;
use crate::store::{self, Assignment, Book, Rules};
use crate::time::{self, CELLS, Day};
use crate::view::{self, ACTIVITIES, RANKS, crew_id, date_arg};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// How many batches can be taken back.
const KEPT: i64 = 200;
const EVER: &str = "9999-12-31";
const DAY_MS: i64 = 86_400_000;

pub struct Item {
    pub crew_id: i64,
    pub day: Day,
    /// May run past 96: the rest is added to the next day.
    pub spans: Spans,
    /// The day as it was read. None: whatever it is now.
    pub rev: Option<String>,
}
#[derive(Debug, Default)]
pub struct Saved {
    pub batch: String,
    /// Days changed, with the ones that work ran over into.
    pub n: usize,
    /// Days that broke no rule before and do now.
    pub new_bad: usize,
    /// The rev each changed day has now.
    pub revs: Vec<(i64, Day, String)>,
}

/// One line of text, cut to `max` letters.
pub fn line(text: &str, max: usize) -> String {
    text.split(char::is_control).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ").trim().chars().take(max).collect()
}

/// A name of 1 to `max` letters.
fn named(text: &str, max: usize, error: &str) -> Out<String> {
    let name = line(text, max + 1);
    if name.is_empty() || name.chars().count() > max { Err(user(error)) } else { Ok(name) }
}

fn done(c: &Connection) -> Rpc {
    db::bump(c)?;
    Ok(json!({}))
}

// ---------- days ----------

fn may_write(b: &Book, d: Day, today: Day) -> Out<()> {
    if b.on(d).is_none() {
        return Err(user("error.off"));
    }
    if d > time::far(today) { Err(user("error.far")) } else { Ok(()) }
}

/// Puts the days in, and then what runs past midnight into the day after each. Says every day it touched.
/// `error.spill_off` names the day that cannot take it.
fn lay(b: &mut Book, days: &BTreeMap<Day, Spans>, rest: bool, today: Day) -> Out<BTreeSet<Day>> {
    let mut touched = BTreeSet::new();
    for (d, spans) in days {
        may_write(b, *d, today)?;
        let part = calc::cut(spans, &[(CELLS, i32::MAX)]);
        b.put(*d, if rest { calc::cut(&b.kept_spans(*d), &part) } else { part });
        touched.insert(*d);
    }
    for (d, spans) in days {
        let over: Spans = calc::cut(spans, &[(i32::MIN, CELLS)]).iter().map(|(x, y)| (x - CELLS, (y - CELLS).min(CELLS))).collect();
        let next = d + 1;
        if over.is_empty() || (rest && b.on(next).is_none()) {
            continue;
        }
        if b.on(next).is_none() {
            return Err(user(format!("error.spill_off {}", time::text(next))));
        }
        may_write(b, next, today)?;
        let kept = b.kept_spans(next);
        b.put(next, if rest { calc::cut(&kept, &over) } else { calc::add(&kept, &over) });
        touched.insert(next);
    }
    Ok(touched)
}

/// Writes days as one batch that can be taken back. None: back to the schedule.
fn write(c: &Connection, batch: &str, crew_id: i64, days: &[(Day, Option<Spans>)]) -> Out<()> {
    if days.is_empty() {
        return Ok(());
    }
    let at = time::now().ms;
    for (d, spans) in days {
        let date = time::text(*d);
        let before: Option<String> = one(c, "SELECT spans FROM days WHERE crew_id = ?1 AND date = ?2", (crew_id, &date), |r| r.get(0))?.flatten();
        let rev = put_day(c, crew_id, &date, spans.as_ref().map(|s| json!(s).to_string()), at)?;
        c.execute("INSERT INTO changes (batch, crew_id, date, before_spans, after_rev) VALUES (?1, ?2, ?3, ?4, ?5)", (batch, crew_id, &date, before, rev))?;
    }
    c.execute("UPDATE crew SET touched_at = ?2 WHERE id = ?1", (crew_id, at))?;
    c.execute("DELETE FROM clocks WHERE crew_id = ?1 AND ended_at IS NOT NULL", [crew_id])?;
    c.execute("DELETE FROM changes WHERE batch NOT IN (SELECT batch FROM changes GROUP BY batch ORDER BY MAX(id) DESC LIMIT ?1)", [KEPT])?;
    Ok(())
}

fn put_day(c: &Connection, crew_id: i64, date: &str, spans: Option<String>, at: i64) -> Out<i64> {
    let sql = "INSERT INTO days (crew_id, date, spans, edited_at) VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT (crew_id, date) DO UPDATE SET spans = excluded.spans, rev = rev + 1, edited_at = excluded.edited_at RETURNING rev";
    Ok(c.query_row(sql, (crew_id, date, spans, at), |r| r.get(0))?)
}

/// Writes what `after` holds on these days.
fn write_book(c: &Connection, batch: &str, after: &Book, days: &BTreeSet<Day>) -> Out<()> {
    let days: Vec<(Day, Option<Spans>)> = days.iter().map(|d| (*d, after.written(*d).and_then(|w| w.spans.clone()))).collect();
    write(c, batch, after.crew.id, &days)
}

/// New days that break a rule because of these ones: the seven days before a cell count.
fn new_bad_of(before: &Book, after: &Book, days: &BTreeSet<Day>) -> usize {
    match (days.first(), days.last()) {
        (Some(from), Some(to)) => new_bad(before, after, *from, to + 7),
        _ => 0,
    }
}

pub fn new_bad(before: &Book, after: &Book, from: Day, to: Day) -> usize {
    (from..=to).filter(|d| before.check(*d).red.is_empty() && !after.check(*d).red.is_empty()).count()
}

/// Every item or none. `force` writes over what somebody else changed since it was read, and nothing else.
pub fn save_days(c: &Connection, items: &[Item], force: bool, today: Day) -> Out<Saved> {
    let mut crews: BTreeMap<i64, BTreeMap<Day, Spans>> = BTreeMap::new();
    for i in items {
        let day = crews.entry(i.crew_id).or_default().entry(i.day).or_default();
        *day = calc::add(day, &calc::cut(&i.spans, &[(i32::MIN, 0), (2 * CELLS, i32::MAX)]));
    }
    let mut out = Saved { batch: batch(), ..Saved::default() };
    let mut works = vec![];
    for (id, days) in &crews {
        let before = store::book(c, *id)?;
        let mut after = before.clone();
        let touched = lay(&mut after, days, false, today)?;
        let old = |i: &&Item| i.crew_id == *id && i.rev.as_ref().is_some_and(|r| *r != before.rev(i.day));
        if !force && items.iter().any(|i| old(&i)) {
            return Err(user("error.changed"));
        }
        works.push((before, after, touched));
    }
    for (before, after, touched) in &works {
        write_book(c, &out.batch, after, touched)?;
        out.n += touched.len();
        out.new_bad += new_bad_of(before, after, touched);
        let saved = store::book(c, before.crew.id)?;
        out.revs.extend(touched.iter().map(|d| (saved.crew.id, *d, saved.rev(*d))));
    }
    db::bump(c)?;
    Ok(out)
}

pub fn days_save(c: &Connection, args: &Value) -> Rpc {
    let mut items = vec![];
    for i in args["items"].as_array().into_iter().flatten() {
        let day = date_arg(&i["date"]).ok_or(user("error.off"))?;
        items.push(Item { crew_id: crew_id(i), day, spans: store::spans_of(&i["spans"]), rev: i["rev"].as_str().map(String::from) });
    }
    let out = save_days(c, &items, args["force"] == true, time::now().day)?;
    let revs: Vec<Value> = out.revs.iter().map(|(id, d, rev)| json!({ "crew_id": id, "date": time::text(*d), "rev": rev })).collect();
    Ok(json!({ "batch": out.batch, "n": out.n, "new_bad": out.new_bad, "revs": revs }))
}

/// The days asked for, once each and in order.
fn dates(args: &Value) -> BTreeSet<Day> {
    args["dates"].as_array().into_iter().flatten().filter_map(date_arg).collect()
}

/// Back to the schedule. A day that is not written stays as it is.
pub fn revert(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    let days = dates(args);
    days.iter().try_for_each(|d| may_write(&b, *d, b.now.day))?;
    let days: Vec<(Day, Option<Spans>)> = days.into_iter().filter(|d| b.written(*d).is_some()).map(|d| (d, None)).collect();
    set(c, &b, &days)
}

/// All rest.
pub fn clear(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    let days = dates(args);
    days.iter().try_for_each(|d| may_write(&b, *d, b.now.day))?;
    let days: Vec<(Day, Option<Spans>)> = days.into_iter().map(|d| (d, Some(vec![]))).collect();
    set(c, &b, &days)
}

fn set(c: &Connection, b: &Book, days: &[(Day, Option<Spans>)]) -> Rpc {
    let batch = batch();
    write(c, &batch, b.crew.id, days)?;
    db::bump(c)?;
    Ok(json!({ "batch": (!days.is_empty()).then_some(batch), "n": days.len() }))
}

/// The same hours in many days. `preview` only tells what would change; its `stamp` holds the rev of each of those days.
pub fn fill(c: &Connection, args: &Value) -> Rpc {
    let before = store::book(c, crew_id(args))?;
    let chosen = dates(args);
    let mode = s(args, "mode");
    let spans = match mode.as_str() {
        "rest_all" => vec![(0, CELLS)],
        _ => calc::cut(&store::spans_of(&args["spans"]), &[(i32::MIN, 0), (2 * CELLS, i32::MAX)]),
    };
    let days: BTreeMap<Day, Spans> = chosen.iter().map(|d| (*d, if mode == "add" { calc::add(&before.kept_spans(*d), &spans) } else { spans.clone() })).collect();
    let mut after = before.clone();
    let touched = lay(&mut after, &days, mode.starts_with("rest"), before.now.day)?;
    let stamp: Vec<String> = touched.iter().map(|d| format!("{}={}", time::text(*d), before.rev(*d))).collect();
    let asked = args["stamp"].as_str().map(|s| s.split(',').collect::<Vec<_>>());
    let changed: Vec<&str> = asked.iter().flat_map(|old| stamp.iter().filter(|x| !old.contains(&x.as_str())).map(|x| &x[..10])).collect();
    let bad = new_bad_of(&before, &after, &touched);
    let preview = args["preview"] == true;
    if preview || !changed.is_empty() {
        let line = |d: &Day| json!({ "date": time::text(*d), "before": before.kept_spans(*d), "after": after.kept_spans(*d), "new_bad": new_bad(&before, &after, *d, *d) > 0, "spill": !chosen.contains(d) });
        let mut out = json!({ "stamp": stamp.join(","), "days": touched.iter().map(line).collect::<Vec<_>>(), "new_bad": bad });
        if !preview {
            out["changed"] = json!(changed);
        }
        return Ok(out);
    }
    let batch = batch();
    write_book(c, &batch, &after, &touched)?;
    db::bump(c)?;
    Ok(json!({ "batch": batch, "n": touched.len(), "new_bad": bad }))
}

/// Takes a batch back, unless one of its days was changed after it.
pub fn undo(c: &Connection, args: &Value) -> Rpc {
    let batch = s(args, "batch");
    let sql = "SELECT x.crew_id, x.date, x.before_spans, x.note, x.after_rev = d.rev FROM changes x LEFT JOIN days d ON d.crew_id = x.crew_id AND d.date = x.date WHERE x.batch = ?1";
    type Change = (i64, String, Option<String>, Option<String>, Option<bool>);
    let list: Vec<Change> = all(c, sql, [&batch], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
    if list.is_empty() || list.iter().any(|x| x.4 != Some(true)) {
        return Err(user("error.undo_changed"));
    }
    let at = time::now().ms;
    for (id, date, before, note, _) in &list {
        put_day(c, *id, date, before.clone(), at)?;
        c.execute("DELETE FROM notes WHERE crew_id = ?1 AND date = ?2 AND text = ?3", (id, date, note))?;
        c.execute("UPDATE crew SET touched_at = ?2 WHERE id = ?1", (id, at))?;
        c.execute("DELETE FROM clocks WHERE crew_id = ?1 AND ended_at IS NOT NULL", [id])?;
    }
    c.execute("DELETE FROM changes WHERE batch = ?1", [&batch])?;
    db::bump(c)?;
    Ok(json!({ "n": list.len() }))
}

// ---------- notes and reasons ----------

/// Empty takes the note away.
pub fn put_note(c: &Connection, crew_id: i64, d: Day, text: &str) -> Out<()> {
    if store::book(c, crew_id)?.on(d).is_none() {
        return Err(user("error.off"));
    }
    let (text, date) = (line(text, 200), time::text(d));
    if text.is_empty() {
        c.execute("DELETE FROM notes WHERE crew_id = ?1 AND date = ?2", (crew_id, date))?;
    } else {
        c.execute("INSERT INTO notes (crew_id, date, text) VALUES (?1, ?2, ?3) ON CONFLICT (crew_id, date) DO UPDATE SET text = excluded.text", (crew_id, date, text))?;
    }
    Ok(())
}

/// Writes a note only where there is none, and lets the batch that changed the day take it back.
pub fn add_note(c: &Connection, batch: &str, crew_id: i64, d: Day, text: &str) -> Out<()> {
    let (text, date) = (line(text, 200), time::text(d));
    if text.is_empty() || c.execute("INSERT INTO notes (crew_id, date, text) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", (crew_id, &date, &text))? == 0 {
        return Ok(());
    }
    c.execute("UPDATE changes SET note = ?4 WHERE batch = ?1 AND crew_id = ?2 AND date = ?3", (batch, crew_id, date, text))?;
    Ok(())
}

pub fn note(c: &Connection, args: &Value) -> Rpc {
    put_note(c, crew_id(args), date_arg(&args["date"]).ok_or(user("error.off"))?, args["text"].as_str().unwrap_or_default())?;
    done(c)
}

/// Why a day broke the rules and what was done: an activity, one of its actions, and a remark. All empty takes it away.
pub fn put_cause(c: &Connection, crew_id: i64, d: Day, activity: &str, action: &str, remark: &str) -> Out<()> {
    if store::book(c, crew_id)?.on(d).is_none() {
        return Err(user("error.off"));
    }
    if (!activity.is_empty() && !ACTIVITIES.iter().any(|(id, _)| *id == activity)) || (!action.is_empty() && !view::actions(activity).contains(&action)) {
        return Err(user("error.cause"));
    }
    let (remark, date) = (line(remark, 200), time::text(d));
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    if activity.is_empty() && remark.is_empty() {
        c.execute("DELETE FROM causes WHERE crew_id = ?1 AND date = ?2", (crew_id, date))?;
    } else {
        let sql = "INSERT INTO causes (crew_id, date, activity, action, remark) VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT (crew_id, date) DO UPDATE SET activity = excluded.activity, action = excluded.action, remark = excluded.remark";
        c.execute(sql, (crew_id, date, some(activity), some(action), remark))?;
    }
    Ok(())
}

pub fn cause(c: &Connection, args: &Value) -> Rpc {
    put_cause(c, crew_id(args), date_arg(&args["date"]).ok_or(user("error.off"))?, &s(args, "activity"), &s(args, "action"), &s(args, "remark"))?;
    done(c)
}

// ---------- the clock ----------

pub fn clock_start(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    if b.on(b.now.day).is_none() {
        return Err(user("error.off"));
    }
    if let Some(at) = b.clock {
        return Ok(json!({ "clock": at }));
    }
    c.execute("INSERT OR REPLACE INTO clocks (crew_id, started_at) VALUES (?1, ?2)", (b.crew.id, b.now.ms))?;
    c.execute("UPDATE crew SET touched_at = ?2 WHERE id = ?1", (b.crew.id, b.now.ms))?;
    db::bump(c)?;
    Ok(json!({ "clock": b.now.ms }))
}

pub fn clock_drop(c: &Connection, args: &Value) -> Rpc {
    c.execute("DELETE FROM clocks WHERE crew_id = ?1", [crew_id(args)])?;
    done(c)
}

/// Ends the work that is going on: what the clock measured becomes work, and what is left of the work it runs into becomes rest.
/// Without a clock it is the work of the schedule that ends.
pub fn clock_stop(c: &Connection, args: &Value) -> Rpc {
    let mut b = store::book(c, crew_id(args))?;
    let (now, clock) = (b.now, b.clock.take());
    let end = args["at"].as_i64().unwrap_or(now.ms);
    if clock.is_some_and(|start| now.ms - start > DAY_MS) && !args["at"].is_i64() {
        return Ok(json!({ "ask": true, "started": clock }));
    }
    if end > now.ms || clock.is_some_and(|start| end < start) {
        return Err(user("error.clock_time"));
    }
    let (ended, end) = (end, time::at(end));
    // Cells counted from the day the work began.
    let (first, from) = match clock.map(time::at) {
        Some(start) => (start.day, start.cell),
        None => {
            let cells = b.cells(end.day - 7, end.day + 1);
            let at = 7 * CELLS as usize + end.cell as usize;
            if !cells[at] || b.stopped() {
                return Err(user("error.clock_none"));
            }
            let from = (at + 1 - cells[..=at].iter().rev().take_while(|c| **c).count()) as i32;
            (end.day - 7 + from / CELLS, from % CELLS)
        }
    };
    if b.on(first).is_none() {
        return Err(user("error.off"));
    }
    let last = (first..=end.day).take_while(|d| b.on(*d).is_some()).last().unwrap_or(first);
    let to = ((end.day - first) * CELLS + end.next()).max(from + 1).min((last - first + 1) * CELLS);
    // What goes on after it, up to the end of the next day.
    let ahead = b.cells(first, first + (to - 1) / CELLS + 2);
    let left = ahead[to as usize..].iter().take_while(|c| **c && ahead[to as usize - 1]).count() as i32;
    let batch = batch();
    let mut days = vec![];
    for d in first..=first + (to + left - 1) / CELLS {
        let zero = (d - first) * CELLS;
        let part = |a: i32, b: i32| (a.max(zero) - zero, b.min(zero + CELLS) - zero);
        let kept = b.kept_spans(d);
        let mut now = calc::cut(&kept, &[part(to, to + left)].into_iter().filter(|(x, y)| y > x).collect::<Spans>());
        if clock.is_some() {
            now = calc::add(&now, &[part(from, to)]);
        }
        if b.on(d).is_some() && (now != kept || (clock.is_some() && zero < to)) {
            days.push((d, Some(now)));
        }
    }
    write(c, &batch, b.crew.id, &days)?;
    c.execute("INSERT OR REPLACE INTO clocks (crew_id, started_at, ended_at) VALUES (?1, ?2, ?2)", (b.crew.id, ended))?;
    db::bump(c)?;
    Ok(json!({ "batch": (!days.is_empty()).then_some(batch), "date": time::text(first), "from": from, "to": to }))
}

// ---------- the schedule ----------

/// Seven days, Monday first. What runs past midnight goes to the next one, and from Sunday to Monday.
fn week_of(v: &Value) -> Vec<Spans> {
    let mut out = vec![vec![]; 7];
    for (i, day) in v.as_array().into_iter().flatten().take(7).enumerate() {
        for (from, to) in store::spans_of(day) {
            out[i].push((from.max(0), to.min(CELLS)));
            out[(i + 1) % 7].push(((from - CELLS).max(0), (to - CELLS).min(CELLS)));
        }
    }
    out.iter().map(|d| calc::join(d)).collect()
}

/// Which assignment a new schedule is for and from when. The first one of an assignment begins with it.
fn schedule_from(b: &Book, args: &Value) -> Out<(Assignment, Day)> {
    let asked = date_arg(&args["from"]);
    let a = asked.and_then(|d| b.on(d)).or_else(|| b.main()).ok_or(user("error.off"))?.clone();
    if b.schedules.get(&a.id).is_none_or(|s| s.is_empty()) {
        return Ok((a.clone(), a.start));
    }
    let from = asked.unwrap_or(b.now.day);
    if !a.holds(from) {
        return Err(user("error.off"));
    }
    if from < b.now.day { Err(user("error.dates")) } else { Ok((a, from)) }
}

pub fn schedule_check(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    let (a, from) = schedule_from(&b, args)?;
    let until = b.schedules.get(&a.id).and_then(|l| l.iter().find(|s| s.from > from)).map(|s| s.from - 1).or(a.end).unwrap_or(Day::MAX);
    let kept = b.days.range(from..=until.max(from)).filter(|(_, w)| w.spans.is_some()).count();
    Ok(json!({ "checks": view::checks_json(&week_of(&args["week"]), b.rules.of(&a.rank, from)), "kept": kept }))
}

pub fn schedule_save(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    if args["rev"].as_str().is_some_and(|r| r != b.schedule_rev()) {
        return Err(user("error.changed"));
    }
    let (a, from) = schedule_from(&b, args)?;
    let week = week_of(&args["week"]);
    if view::week_check(&week, b.rules.of(&a.rank, from)).iter().any(|i| !i.is_empty()) {
        return Err(user("error.schedule_bad"));
    }
    let sql = "INSERT INTO schedules (assignment_id, from_date, week) VALUES (?1, ?2, ?3) ON CONFLICT (assignment_id, from_date) DO UPDATE SET week = excluded.week";
    c.execute(sql, (a.id, time::text(from), json!(week).to_string()))?;
    let flag = |k: &str, now: bool| args[k].as_bool().unwrap_or(now);
    c.execute("UPDATE assignments SET watch = ?2, may_vary = ?3, rev = rev + 1 WHERE id = ?1", (a.id, flag("watch", a.watch), flag("may_vary", a.may_vary)))?;
    done(c)
}

// ---------- crew ----------

/// `#id` for a rank that comes with the plugin, by id or by its name in the app's language. Any other rank is kept as typed.
pub fn rank_of(app: &App, text: &str) -> Out<String> {
    let known = |id: &str| RANKS.iter().any(|(r, _)| *r == id);
    if text.trim().strip_prefix('#').is_some_and(known) {
        return Ok(text.trim().to_string());
    }
    let own = named(text.trim().trim_start_matches(['#', ' ']), 50, "error.rank")?;
    let env = app.env();
    let same = |id: &str| env.texts.t(&env.lang, &format!("rank.{id}"), &[]).to_lowercase() == own.to_lowercase();
    Ok(RANKS.iter().find(|(id, _)| same(id)).map_or(own.clone(), |(id, _)| format!("#{id}")))
}

/// For an assistant, which may write a rank in another language than the screen has. One that somebody on board has as text stays text.
pub fn rank_in(app: &App, books: &[Book], text: &str) -> Out<String> {
    let rank = rank_of(app, text)?;
    if rank.starts_with('#') || books.iter().flat_map(|b| &b.assignments).any(|a| a.rank == rank) {
        return Ok(rank);
    }
    let (texts, low) = (app.env().texts, rank.to_lowercase());
    // Able Seaman (AB) is said without the short form too.
    let named = |name: String| name == low || name.split(" (").next() == Some(low.as_str());
    let same = |id: &str| id == low || crate::LANGS.iter().any(|l| named(texts.t(l, &format!("rank.{id}"), &[]).to_lowercase()));
    Ok(RANKS.iter().find(|(id, _)| same(id)).map_or(rank, |(id, _)| format!("#{id}")))
}

/// An assignment as it was sent, not saved. `id` 0: a new one.
fn assignment_of(app: &App, crew_id: i64, v: &Value) -> Out<Assignment> {
    let rank = rank_of(app, v["rank"].as_str().unwrap_or_default())?;
    let today = time::now().day;
    let start = date_arg(&v["start"]).filter(|d| (time::from_ymd(1990, 1, 1).unwrap_or(0)..=time::months_on(today, 12)).contains(d)).ok_or(user("error.dates"))?;
    let end = match v["end"].as_str().unwrap_or_default() {
        "" => None,
        text => Some(time::parse(text).filter(|e| *e >= start).ok_or(user("error.dates"))?),
    };
    let on = |k: &str| v[k].as_bool().unwrap_or(false);
    Ok(Assignment { id: v["id"].as_i64().unwrap_or(0), crew_id, rank, start, end, watch: on("watch"), may_vary: on("may_vary"), note: line(v["note"].as_str().unwrap_or_default(), 200), rev: v["rev"].as_i64().unwrap_or(0) })
}

fn no_overlap(b: &Book, a: &Assignment) -> Out<()> {
    let meets = |o: &&Assignment| o.id != a.id && a.end.is_none_or(|e| o.start <= e) && o.end.is_none_or(|e| a.start <= e);
    if b.assignments.iter().any(|o| meets(&o)) { Err(user("error.overlap")) } else { Ok(()) }
}

fn insert_assignment(c: &Connection, a: &Assignment) -> Out<i64> {
    c.execute(
        "INSERT INTO assignments (crew_id, rank, start_date, end_date, watch, may_vary, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![a.crew_id, a.rank, time::text(a.start), a.end.map(time::text), a.watch, a.may_vary, a.note],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn crew_save(app: &App, c: &Connection, args: &Value) -> Rpc {
    let name = named(args["name"].as_str().unwrap_or_default(), 100, "error.name")?;
    let first = args["assignment"].is_object().then(|| assignment_of(app, 0, &args["assignment"])).transpose()?;
    let usual = first.as_ref().and_then(|a| RANKS.iter().find(|(id, _)| a.rank.strip_prefix('#') == Some(id))).map_or("other", |(_, dept)| dept);
    let dept = s(args, "dept");
    let id = match args["id"].as_i64() {
        Some(id) => {
            let b = store::book(c, id)?;
            if args["rev"].as_i64().is_some_and(|r| r != b.crew.rev) {
                return Err(user("error.changed"));
            }
            let dept = if known_dept(&dept) { &dept } else { &b.crew.dept };
            c.execute("UPDATE crew SET name = ?2, dept = ?3, rev = rev + 1 WHERE id = ?1", (id, &name, dept))?;
            id
        }
        None => {
            c.execute("INSERT INTO crew (name, dept) VALUES (?1, ?2)", (&name, if known_dept(&dept) { &dept } else { usual }))?;
            c.last_insert_rowid()
        }
    };
    if let Some(a) = first {
        let a = Assignment { id: 0, crew_id: id, ..a };
        no_overlap(&store::book(c, id)?, &a)?;
        insert_assignment(c, &a)?;
    }
    db::bump(c)?;
    let others = all(c, "SELECT name FROM crew WHERE id <> ?1", [id], |r| r.get::<_, String>(0))?;
    Ok(json!({ "id": id, "same_name": others.iter().any(|n| n.to_lowercase() == name.to_lowercase()) }))
}

fn known_dept(dept: &str) -> bool {
    ["deck", "engine", "catering", "other"].contains(&dept)
}

pub fn crew_delete(c: &Connection, args: &Value) -> Rpc {
    if c.execute("DELETE FROM crew WHERE id = ?1", [args["id"].as_i64()])? == 0 {
        return Err(user("error.gone"));
    }
    sample::forget_ship(c)?;
    done(c)
}

const KEEP: &str = "crew_id = ?1 AND date BETWEEN ?2 AND ?3 AND NOT date BETWEEN ?4 AND ?5";

/// What a person has written on the days of `a` that `next` does not hold. None: nothing.
fn lost(c: &Connection, a: &Assignment, next: Option<&Assignment>) -> Out<Option<Value>> {
    let p = out_of(a, next);
    let n = |sql: String| count(c, &sql, (a.crew_id, &p[0], &p[1], &p[2], &p[3]));
    let days = n(format!("SELECT COUNT(*) FROM days WHERE spans IS NOT NULL AND {KEEP}"))?;
    let (notes, causes) = (n(format!("SELECT COUNT(*) FROM notes WHERE {KEEP}"))?, n(format!("SELECT COUNT(*) FROM causes WHERE {KEEP}"))?);
    Ok((days + notes + causes > 0).then(|| json!({ "lost": { "days": days, "notes": notes, "causes": causes } })))
}

fn out_of(a: &Assignment, next: Option<&Assignment>) -> [String; 4] {
    let ends = |a: &Assignment| [time::text(a.start), a.end.map_or(EVER.into(), time::text)];
    let ([x, y], [z, w]) = (ends(a), next.map_or(["1".into(), "0".into()], ends));
    [x, y, z, w]
}

/// The days stay as rows put back to the schedule, so that their rev never goes back.
fn forget(c: &Connection, a: &Assignment, next: Option<&Assignment>) -> Out<()> {
    let p = out_of(a, next);
    for sql in ["UPDATE days SET spans = NULL, rev = rev + 1 WHERE", "DELETE FROM notes WHERE", "DELETE FROM causes WHERE"] {
        c.execute(&format!("{sql} {KEEP}"), (a.crew_id, &p[0], &p[1], &p[2], &p[3]))?;
    }
    Ok(())
}

fn owner(c: &Connection, id: i64) -> Out<Option<i64>> {
    Ok(one(c, "SELECT crew_id FROM assignments WHERE id = ?1", [id], |r| r.get(0))?)
}

pub fn assignment_save(app: &App, c: &Connection, args: &Value) -> Rpc {
    let Some(id) = args["id"].as_i64() else {
        let b = store::book(c, crew_id(args))?;
        let a = assignment_of(app, b.crew.id, args)?;
        no_overlap(&b, &a)?;
        let id = insert_assignment(c, &a)?;
        db::bump(c)?;
        return Ok(json!({ "id": id }));
    };
    let b = store::book(c, owner(c, id)?.ok_or(user("error.changed"))?)?;
    let old = b.assignments.iter().find(|a| a.id == id).ok_or(user("error.changed"))?;
    let a = assignment_of(app, b.crew.id, args)?;
    if !args["rev"].is_null() && a.rev != old.rev {
        return Err(user("error.changed"));
    }
    no_overlap(&b, &a)?;
    if let Some(lost) = lost(c, old, Some(&a))?.filter(|_| args["confirm"] != true) {
        return Ok(lost);
    }
    forget(c, old, Some(&a))?;
    c.execute(
        "UPDATE assignments SET rank = ?2, start_date = ?3, end_date = ?4, watch = ?5, may_vary = ?6, note = ?7, rev = rev + 1 WHERE id = ?1",
        params![id, a.rank, time::text(a.start), a.end.map(time::text), a.watch, a.may_vary, a.note],
    )?;
    // The first schedule begins with the assignment. Those before it or after its end have no day left.
    let list = b.schedules.get(&id).map_or(&[][..], Vec::as_slice);
    if let Some(first) = list.iter().rev().find(|s| s.from <= a.start).or(list.first()) {
        for s in list.iter().filter(|s| s.id != first.id && (s.from < first.from || a.end.is_some_and(|e| s.from > e))) {
            c.execute("DELETE FROM schedules WHERE id = ?1", [s.id])?;
        }
        c.execute("UPDATE schedules SET from_date = ?2 WHERE id = ?1", (first.id, time::text(a.start)))?;
    }
    db::bump(c)?;
    Ok(json!({ "id": id }))
}

pub fn assignment_delete(c: &Connection, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let b = store::book(c, owner(c, id)?.ok_or(user("error.changed"))?)?;
    let a = b.assignments.iter().find(|a| a.id == id).ok_or(user("error.changed"))?;
    if let Some(lost) = lost(c, a, None)?.filter(|_| args["confirm"] != true) {
        return Ok(lost);
    }
    forget(c, a, None)?;
    c.execute("DELETE FROM assignments WHERE id = ?1", [id])?;
    done(c)
}

/// The people to see together from now on.
pub fn team_pick(c: &Connection, args: &Value) -> Rpc {
    let ids = store::ids(&args["crew"]);
    db::put_setting(c, "team", &json!(ids[..ids.len().min(view::TOGETHER)]))?;
    done(c)
}

// ---------- the ship and its rules ----------

pub fn ship(c: &Connection, args: &Value) -> Rpc {
    let old = store::ship(c)?;
    if args["rev"].as_i64().is_some_and(|r| old["rev"] != r) {
        return Err(user("error.changed"));
    }
    let imo = s(args, "imo");
    if !imo.is_empty() && (imo.len() != 7 || !imo.bytes().all(|b| b.is_ascii_digit())) {
        return Err(user("error.imo"));
    }
    let rev = old["rev"].as_i64().unwrap_or(0) + 1;
    let of = |k: &str| line(args[k].as_str().unwrap_or_default(), 100);
    db::put_setting(c, "ship", &json!({ "name": of("name"), "imo": imo, "flag": of("flag"), "rev": rev }))?;
    db::bump(c)?;
    Ok(json!({ "rev": rev }))
}

/// A limit in cells. Null: there is none.
fn limit(v: &Value, most: i64) -> Out<Option<i32>> {
    match v {
        Value::Null => Ok(None),
        v => v.as_i64().filter(|n| (1..=most).contains(n)).map(|n| Some(n as i32)).ok_or(user("error.rule_number")),
    }
}

/// A rule as it was sent. What comes with the plugin only takes its three switches.
fn rule_of(v: &Value, old: Option<&Rule>) -> Out<Rule> {
    let on = |k: &str| v[k].as_bool().unwrap_or(false);
    let rest = v["basis"].as_str().map_or(old.is_none_or(|o| o.rest), |b| b != "work");
    let hour = |k: &str, usual: i32, most: i64| if v[k].is_null() { Ok(usual) } else { limit(&v[k], most).and_then(|n| n.filter(|n| *n >= 4).ok_or(user("error.rule_number"))) };
    let mut r = Rule {
        id: old.map_or(0, |o| o.id),
        key: None,
        name: line(v["name"].as_str().unwrap_or_default(), 101),
        about: line(v["about"].as_str().unwrap_or_default(), 100),
        rest,
        cont: limit(&v["cont"], 95)?,
        day: limit(&v["day"], if rest { 95 } else { 96 })?,
        week: limit(&v["week"], if rest { 671 } else { 672 })?,
        split: limit(&v["split"], 95)?,
        opa: on("opa"),
        opa_day: hour("opa_day", 60, 96)?,
        opa_three: hour("opa_three", 144, 288)?,
        ex_day: false,
        ex_week: false,
        rev: v["rev"].as_i64().unwrap_or(0),
    };
    if let Some(o) = old.filter(|o| o.key.is_some()) {
        let numbers = |r: &Rule| (r.rest, r.cont, r.day, r.week, r.split, r.opa_day, r.opa_three);
        if numbers(&r) != numbers(o) {
            return Err(user("error.rule_fixed"));
        }
        let stcw = o.key.as_deref() == Some("stcw");
        return Ok(Rule { opa: r.opa, ex_day: stcw && on("ex_day"), ex_week: stcw && on("ex_week"), rev: r.rev, ..o.clone() });
    }
    if rest {
        r.split = r.day;
    }
    let too_long = rest && r.cont.zip(r.day).is_some_and(|(cont, day)| cont > day);
    if too_long || (r.cont.is_none() && r.day.is_none() && r.week.is_none() && r.split.is_none() && !r.opa) {
        return Err(user("error.rule_number"));
    }
    Ok(r)
}

/// The rule that is changed, if there is one, and what it becomes.
fn sent(rules: &Rules, args: &Value) -> Out<Rule> {
    let v = &args["rule"];
    let old = v["id"].as_i64().map(|id| rules.get(id).ok_or(user("error.changed"))).transpose()?;
    rule_of(v, old)
}

fn red_days(b: &Book, days: impl Iterator<Item = Day>) -> usize {
    days.filter(|d| !b.check(*d).red.is_empty()).count()
}

/// How many days of the past year break the rule as it is, and as it would be.
pub fn rule_check(c: &Connection, args: &Value) -> Rpc {
    let mut rules = store::rules(c)?;
    let new = sent(&rules, args)?;
    let today = time::now().day;
    if let Some(r) = rules.list.iter_mut().find(|r| r.id == new.id) {
        *r = new.clone();
    }
    let rules = Rc::new(rules);
    let (mut before, mut after, mut people) = (0, 0, 0);
    for b in store::books(c)? {
        let days = || b.boarded(view::year_ago(today), today).filter(|d| b.rule(*d).id == new.id);
        before += red_days(&b, days());
        after += red_days(&b.with_rules(&rules), days());
        people += (b.on(today).is_some() && b.rule(today).id == new.id) as i32;
    }
    Ok(json!({ "before": before, "after": after, "people": people }))
}

pub fn rule_save(c: &Connection, args: &Value) -> Rpc {
    let rules = store::rules(c)?;
    let r = sent(&rules, args)?;
    if r.key.is_none() && (r.name.is_empty() || r.name.chars().count() > 100) {
        return Err(user("error.name"));
    }
    if rules.get(r.id).is_some_and(|o| !args["rule"]["rev"].is_null() && o.rev != r.rev) {
        return Err(user("error.changed"));
    }
    let basis = if r.rest { "rest" } else { "work" };
    let sql = if r.id == 0 {
        "INSERT INTO rules (id, name, about, basis, cont, per_day, per_week, split, opa, opa_day, opa_three, ex_day, ex_week) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) RETURNING id"
    } else {
        "UPDATE rules SET name = ?2, about = ?3, basis = ?4, cont = ?5, per_day = ?6, per_week = ?7, split = ?8, opa = ?9, opa_day = ?10, opa_three = ?11, ex_day = ?12, ex_week = ?13, rev = rev + 1 WHERE id = ?1 RETURNING id"
    };
    let id: i64 = c.query_row(sql, params![(r.id > 0).then_some(r.id), r.name, r.about, basis, r.cont, r.day, r.week, r.split, r.opa, r.opa_day, r.opa_three, r.ex_day, r.ex_week], |x| x.get(0))?;
    db::bump(c)?;
    Ok(json!({ "id": id }))
}

pub fn rule_delete(c: &Connection, args: &Value) -> Rpc {
    let rules = store::rules(c)?;
    let r = args["id"].as_i64().and_then(|id| rules.get(id)).ok_or(user("error.changed"))?;
    if r.key.is_some() {
        return Err(user("error.rule_fixed"));
    }
    if !view::used(&rules, r.id).is_empty() {
        return Err(user("error.rule_used"));
    }
    c.execute("DELETE FROM rules WHERE id = ?1", [r.id])?;
    done(c)
}

/// Gives the ship or a rank another rule from a day on. `preview` tells what that does to the days and schedules it reaches.
pub fn rule_apply(app: &App, c: &Connection, args: &Value) -> Rpc {
    let mut rules = store::rules(c)?;
    let today = time::now().day;
    let rank = args["rank"].as_str().filter(|r| !r.is_empty()).map(|r| rank_of(app, r)).transpose()?.unwrap_or_default();
    let id = args["rule_id"].as_i64();
    if id.is_some_and(|id| rules.get(id).is_none()) {
        return Err(user("error.changed"));
    }
    let from = if args["from"].is_null() { Some(today) } else { date_arg(&args["from"]) };
    let from = from.filter(|d| (time::from_ymd(1990, 1, 1).unwrap_or(0)..=time::months_on(today, 12)).contains(d)).ok_or(user("error.dates"))?;
    if rank.is_empty() && id.is_none() {
        return Err(user("error.failed"));
    }
    if args["preview"] == true {
        let uses = rules.uses.entry(rank).or_default();
        uses.retain(|(d, _)| *d != from);
        uses.push((from, id));
        uses.sort_unstable_by_key(|(d, _)| *d);
        return reach(c, &Rc::new(rules), from, today);
    }
    c.execute("INSERT INTO rule_use (rank, from_date, rule_id) VALUES (?1, ?2, ?3) ON CONFLICT (rank, from_date) DO UPDATE SET rule_id = excluded.rule_id", (&rank, time::text(from), id))?;
    // A rank that goes back to the ship's rule before it had one of its own has nothing to say.
    c.execute("DELETE FROM rule_use AS u WHERE rank <> '' AND rule_id IS NULL AND NOT EXISTS (SELECT 1 FROM rule_use WHERE rank = u.rank AND from_date < u.from_date)", [])?;
    done(c)
}

fn reach(c: &Connection, rules: &Rc<Rules>, from: Day, today: Day) -> Rpc {
    let to = time::far(today).max(from + 30);
    let (mut before, mut after, mut bad) = (0, 0, 0);
    for b in store::books(c)? {
        let new = b.with_rules(rules);
        let days = || b.boarded(from.max(view::year_ago(today)), to).filter(|d| b.rule(*d).id != new.rule(*d).id);
        before += red_days(&b, days());
        after += red_days(&new, days());
        let breaks = b.assignments.iter().any(|a| {
            let list = b.schedules.get(&a.id).map_or(&[][..], Vec::as_slice);
            (0..list.len()).any(|i| {
                let (first, last) = (list[i].from.max(from), list.get(i + 1).map(|n| n.from - 1).or(a.end).unwrap_or(Day::MAX));
                let rule = rules.of(&a.rank, first);
                first <= last && rule.id != b.rules.of(&a.rank, first).id && view::week_check(&list[i].week, rule).iter().any(|x| !x.is_empty())
            })
        });
        bad += breaks as i32;
    }
    Ok(json!({ "bad_schedules": bad, "before": before, "after": after }))
}
