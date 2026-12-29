//! Study entries and the one that runs. Moments are kept to the second; a form works in minutes.
use crate::clock::{self, Ctx, DAY, HOUR, MINUTE};
use crate::db;
use crate::rpc::{Out, Rpc, Wrong, clip, s, user, wrong};
use crate::subjects::known;
use chrono::NaiveDate;
use rusqlite::{Connection, Row, ToSql, params, params_from_iter};
use serde_json::{Value, json};

pub const MEMO_MAX: usize = 200;
/// After this long the person is asked whether they still study.
const ASK_AFTER: i64 = 4 * HOUR;
/// Where a day without entries starts.
pub const MORNING: i64 = 9 * 60;

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Entry {
    pub id: i64,
    pub subject_id: Option<i64>,
    pub name: Option<String>,
    pub color: Option<i64>,
    pub memo: String,
    pub start: i64,
    /// Empty while it runs.
    pub end: Option<i64>,
    pub how: String,
    pub kept_at: Option<i64>,
    pub sample: bool,
    pub batch: String,
}

const FROM: &str = "SELECT e.id, e.subject_id, s.name, s.color, e.memo, e.start_at, e.end_at, e.how, e.kept_at, e.sample, e.batch
    FROM entries e LEFT JOIN subjects s ON s.id = e.subject_id";

impl Entry {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Entry {
            id: r.get(0)?,
            subject_id: r.get(1)?,
            name: r.get(2)?,
            color: r.get(3)?,
            memo: r.get(4)?,
            start: r.get(5)?,
            end: r.get(6)?,
            how: r.get(7)?,
            kept_at: r.get(8)?,
            sample: r.get(9)?,
            batch: r.get(10)?,
        })
    }

    /// Until now while it runs. A clock that was set back gives 0.
    pub fn secs(&self, now: i64) -> i64 {
        (self.end.unwrap_or(now) - self.start).max(0)
    }

    pub fn day(&self) -> NaiveDate {
        clock::day_of(self.start)
    }

    pub fn json(&self, now: i64) -> Value {
        json!({ "id": self.id, "subject_id": self.subject_id, "name": self.name, "color": self.color, "memo": self.memo, "start": self.start, "end": self.end,
            "date": self.day().to_string(), "from": clock::hm(self.start), "to": self.end.map(clock::hm), "next_day": self.end.map(|e| clock::day_of(e) != self.day()),
            "secs": self.secs(now), "how": self.how, "sample": self.sample })
    }

    /// All that `restore` needs.
    fn raw(&self) -> Value {
        json!({ "id": self.id, "subject_id": self.subject_id, "memo": self.memo, "start": self.start, "end": self.end, "how": self.how, "kept_at": self.kept_at,
            "sample": self.sample, "batch": self.batch })
    }
}

/// An entry that is over.
pub fn get(c: &Connection, id: i64) -> Out<Entry> {
    db::one(c, &format!("{FROM} WHERE e.id = ?1 AND e.end_at IS NOT NULL"), [id], Entry::of)?.ok_or_else(|| user("error.gone"))
}

pub fn running(c: &Connection) -> Out<Option<Entry>> {
    Ok(db::one(c, &format!("{FROM} WHERE e.end_at IS NULL"), [], Entry::of)?)
}

fn must_run(c: &Connection) -> Out<Entry> {
    running(c)?.ok_or_else(|| user("error.not_running"))
}

/// What runs, when it is what the screen shows. Without an `id` it is whatever runs.
fn shown(c: &Connection, args: &Value) -> Out<Entry> {
    let e = must_run(c)?;
    if args["id"].as_i64().is_some_and(|id| id != e.id) { Err(user("error.switched")) } else { Ok(e) }
}

/// Entries that are over and started on these days, the newest first.
pub fn between(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Entry>> {
    let span = [clock::at(from, 0), clock::at(clock::shift(to, 1), 0)];
    Ok(db::all(c, &format!("{FROM} WHERE e.end_at IS NOT NULL AND e.start_at >= ?1 AND e.start_at < ?2 ORDER BY e.start_at DESC, e.id DESC"), span, Entry::of)?)
}

pub fn first_day(c: &Connection) -> Out<Option<NaiveDate>> {
    let first: Option<i64> = c.query_row("SELECT MIN(start_at) FROM entries WHERE end_at IS NOT NULL", [], |r| r.get(0))?;
    Ok(first.map(clock::day_of))
}

fn insert(c: &Connection, subject_id: Option<i64>, memo: &str, start: i64, end: Option<i64>, how: &str) -> Out<i64> {
    add(c, subject_id, memo, (start, end), how, false, "")
}

pub fn add(c: &Connection, subject_id: Option<i64>, memo: &str, (start, end): (i64, Option<i64>), how: &str, sample: bool, batch: &str) -> Out<i64> {
    c.execute(
        "INSERT INTO entries (subject_id, memo, start_at, end_at, how, sample, batch) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![subject_id, clip(memo, MEMO_MAX), start, end, how, sample, batch],
    )?;
    Ok(c.last_insert_rowid())
}

// ---- the one that runs

fn run_json(c: &Connection, ctx: &Ctx) -> Rpc {
    Ok(json!({ "entry": must_run(c)?.json(ctx.now) }))
}

pub fn running_json(c: &Connection, ctx: &Ctx) -> Rpc {
    let Some(e) = running(c)? else { return Ok(Value::Null) };
    let mut v = e.json(ctx.now);
    v["ask_at"] = json!(e.start.max(e.kept_at.unwrap_or(e.start)) + ASK_AFTER);
    v["over_day"] = json!(ctx.now - e.start > DAY);
    v["in_today"] = json!(e.day() == ctx.today());
    v["in_week"] = json!(e.day() >= ctx.week_from(ctx.today()));
    Ok(v)
}

fn end_running(c: &Connection, ctx: &Ctx, e: &Entry, end: Option<i64>) -> Out<Entry> {
    if end.is_none() && ctx.now - e.start > DAY {
        return Err(user("error.need_end"));
    }
    // At least a second, also when the clock was set back.
    let end = end.unwrap_or(ctx.now).max(e.start + 1);
    c.execute("UPDATE entries SET end_at = ?2, kept_at = NULL WHERE id = ?1", [e.id, end])?;
    get(c, e.id)
}

fn go(c: &Connection, ctx: &Ctx, subject_id: Option<i64>, memo: &str, same: impl Fn(&Entry) -> bool) -> Rpc {
    let was = running(c)?;
    if let Some(e) = was.as_ref().filter(|e| same(e)) {
        return Ok(json!({ "entry": e.json(ctx.now), "stopped": null, "same": true }));
    }
    let stopped = was.map(|e| end_running(c, ctx, &e, None)).transpose()?;
    insert(c, subject_id, memo, ctx.now, None, "timer")?;
    db::bump(c)?;
    Ok(json!({ "entry": must_run(c)?.json(ctx.now), "stopped": stopped.map(|e| e.json(ctx.now)), "same": false }))
}

pub fn start(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let subject_id = known(c, &args["subject_id"])?;
    go(c, ctx, subject_id, &s(args, "memo"), |e| e.subject_id == subject_id)
}

/// Starts a new entry with the subject and the memo of an earlier one.
pub fn go_on(c: &Connection, ctx: &Ctx, id: i64) -> Rpc {
    let of = get(c, id)?;
    go(c, ctx, of.subject_id, &of.memo, |e| (e.subject_id, &e.memo) == (of.subject_id, &of.memo))
}

/// A day and a time in two boxes. An empty day is worked out by `day`.
fn moment(args: &Value, day: impl FnOnce(i64) -> NaiveDate) -> Result<i64, Wrong> {
    let time = clock::read_time(&s(args, "time")).ok_or(("time", "bad.time"))?;
    let date = s(args, "date");
    let day = if date.is_empty() { day(time) } else { clock::read_day(&date).ok_or(("date", "bad.date"))? };
    Ok(clock::at(day, time))
}

pub fn stop(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let e = shown(c, args)?;
    let given = !s(args, "date").is_empty() || !s(args, "time").is_empty();
    let end = if given {
        // Without a day: the first such time after the start.
        let found = moment(args, |t| clock::shift(e.day(), i64::from(t <= clock::minute_of(e.start)))).and_then(|end| match end - e.start {
            _ if end > ctx.now => Err(("time", "bad.future")),
            n if n <= 0 => Err(("time", "bad.zero")),
            n if n > DAY => Err(("time", "bad.too_long")),
            _ => Ok(end),
        });
        match found {
            Ok(end) => Some(end),
            Err(bad) => return Ok(wrong(&[bad])),
        }
    } else {
        None
    };
    let e = end_running(c, ctx, &e, end)?;
    db::bump(c)?;
    Ok(json!({ "entry": e.json(ctx.now) }))
}

/// Changes what is given of the running entry.
pub fn update_running(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    // A memo belongs to what it was written for, also when that was stopped in the meantime.
    if let (Some(id), Some(memo)) = (args["id"].as_i64(), args["memo"].as_str())
        && running(c)?.is_none_or(|e| e.id != id)
    {
        c.execute("UPDATE entries SET memo = ?2 WHERE id = ?1", params![get(c, id)?.id, clip(memo, MEMO_MAX)])?;
        db::bump(c)?;
        return Ok(json!({ "entry": get(c, id)?.json(ctx.now) }));
    }
    let e = shown(c, args)?;
    let subject_id = args.get("subject_id").map_or(Ok(e.subject_id), |id| known(c, id))?;
    let memo = args["memo"].as_str().map_or_else(|| e.memo.clone(), |m| clip(m, MEMO_MAX));
    let (date, time) = (e.day().to_string(), clock::hm(e.start));
    let asked = json!({ "date": args["date"].as_str().unwrap_or(&date), "time": args["time"].as_str().unwrap_or(&time) });
    let start = if asked == json!({ "date": date, "time": time }) {
        e.start
    } else {
        match moment(&asked, |_| e.day()) {
            Err(bad) => return Ok(wrong(&[bad])),
            Ok(at) if at > ctx.now => return Ok(wrong(&[("time", "bad.start_future")])),
            Ok(at) if ctx.now - at > DAY => return Ok(wrong(&[("time", "bad.start_far")])),
            Ok(at) => at,
        }
    };
    c.execute("UPDATE entries SET subject_id = ?2, memo = ?3, start_at = ?4 WHERE id = ?1", params![e.id, subject_id, memo, start])?;
    db::bump(c)?;
    run_json(c, ctx)
}

pub fn keep(c: &Connection, ctx: &Ctx) -> Rpc {
    c.execute("UPDATE entries SET kept_at = ?2 WHERE id = ?1", [must_run(c)?.id, ctx.now])?;
    db::bump(c)?;
    run_json(c, ctx)
}

pub fn discard(c: &Connection, args: &Value) -> Rpc {
    let e = shown(c, args)?;
    c.execute("DELETE FROM entries WHERE id = ?1", [e.id])?;
    db::bump(c)?;
    Ok(json!({ "removed": [e.raw()] }))
}

// ---- entries written by hand

/// How long the given spans cover of `start..end`.
fn covered(start: i64, end: i64, spans: impl Iterator<Item = (i64, i64)>) -> i64 {
    let mut spans: Vec<(i64, i64)> = spans.map(|(a, b)| (a.max(start), b.min(end))).filter(|(a, b)| a < b).collect();
    spans.sort_unstable();
    let (mut sum, mut upto) = (0, start);
    for (a, b) in spans {
        sum += (b - a.max(upto)).max(0);
        upto = upto.max(b);
    }
    sum
}

/// Time counted more than once.
pub fn overlap_of(entries: &[&Entry], now: i64) -> i64 {
    let span = |e: &&Entry| (e.start, e.start + e.secs(now));
    let ends = entries.iter().map(|e| span(e).1).max().unwrap_or(0);
    let starts = entries.iter().map(|e| e.start).min().unwrap_or(0);
    entries.iter().map(|e| e.secs(now)).sum::<i64>() - covered(starts, ends, entries.iter().map(span))
}

/// Other entries at the same time, the running one included.
pub fn touching(c: &Connection, ctx: &Ctx, start: i64, end: i64, but: Option<i64>) -> Out<Vec<Entry>> {
    let sql = format!("{FROM} WHERE e.start_at < ?2 AND COALESCE(e.end_at, ?3) > ?1 AND e.id IS NOT ?4 ORDER BY e.start_at");
    Ok(db::all(c, &sql, params![start, end, ctx.now, but], Entry::of)?)
}

/// How much of `start..end` is taken by other entries or by `more`.
pub fn overlap(c: &Connection, ctx: &Ctx, (start, end): (i64, i64), but: Option<i64>, more: &[(i64, i64)]) -> Out<i64> {
    let there = touching(c, ctx, start, end, but)?;
    Ok(covered(start, end, there.iter().map(|e| (e.start, e.end.unwrap_or(ctx.now))).chain(more.iter().copied())))
}

/// Why a span cannot be an entry.
pub fn limits(ctx: &Ctx, start: i64, secs: i64) -> Option<Wrong> {
    match secs {
        _ if clock::day_of(start) > ctx.today() => Some(("date", "bad.future")),
        _ if start > ctx.now => Some(("from", "bad.future")),
        n if n <= 0 => Some(("length", "bad.zero")),
        n if n > DAY => Some(("length", "bad.too_long")),
        n if start + n > ctx.now => Some(("to", "bad.future")),
        _ => None,
    }
}

/// Where the last entry of a day ended, to the next full minute. Nothing when it went on past midnight.
pub fn last_end(c: &Connection, day: NaiveDate) -> Out<Option<i64>> {
    let last = between(c, day, day)?.iter().filter_map(|e| e.end).max().map(clock::ceil);
    Ok(last.filter(|end| clock::day_of(*end) == day))
}

/// Where `secs` fit between `from` and `to` without touching an entry, the running one, or a span of `more`: the first such place, or the last.
pub fn gap(c: &Connection, ctx: &Ctx, (from, to): (i64, i64), secs: i64, more: &[(i64, i64)], last: bool) -> Out<Option<i64>> {
    let there = touching(c, ctx, from, to, None)?;
    let mut spans: Vec<(i64, i64)> = there.iter().map(|e| (clock::floor(e.start), clock::ceil(e.end.unwrap_or(ctx.now)))).chain(more.iter().copied()).collect();
    spans.retain(|(a, b)| *a < to && *b > from);
    spans.push((to, to));
    spans.sort_unstable();
    let (mut found, mut free) = (None, from);
    for (a, b) in spans {
        if a - free >= secs {
            found = Some(if last { a - secs } else { free });
            if !last {
                break;
            }
        }
        free = free.max(b);
    }
    Ok(found)
}

pub fn free_start(c: &Connection, day: NaiveDate) -> Out<i64> {
    Ok(last_end(c, day)?.unwrap_or_else(|| clock::at(day, MORNING)))
}

fn span_json(ctx: &Ctx, start: i64, secs: i64) -> Value {
    let (day, end) = (clock::day_of(start), start + secs);
    json!({ "date": day.to_string(), "from": clock::hm(start), "to": clock::hm(end), "next_day": clock::day_of(end) != day, "secs": secs, "length": ctx.dur(secs) })
}

/// What an empty form starts with.
pub fn defaults(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let day = clock::read_day(&s(args, "date")).unwrap_or_else(|| ctx.today());
    let now = ctx.minute();
    if day != ctx.today() {
        let start = free_start(c, day)?;
        let left = now - start;
        return Ok(span_json(ctx, start, if left >= MINUTE { left.min(HOUR) } else { HOUR }));
    }
    let start = last_end(c, day)?.filter(|end| now - end >= MINUTE).map_or(now - HOUR, |end| end.max(now - HOUR));
    Ok(span_json(ctx, start, now - start))
}

/// The start and the length that the boxes of a form say, after the box `changed` was changed: a new start or day moves the end,
/// a new end changes the length, a new length moves the end.
pub fn fit(ctx: &Ctx, form: &Value, secs: Option<i64>, changed: &str) -> Result<(i64, Option<i64>), Vec<Wrong>> {
    let day = clock::read_day(&s(form, "date")).ok_or(("date", "bad.date"));
    let from = clock::read_time(&s(form, "from")).ok_or(("from", "bad.time"));
    let (day, from) = match (day, from) {
        (Ok(day), Ok(from)) => (day, from),
        (day, from) => return Err([day.err(), from.err()].into_iter().flatten().collect()),
    };
    let start = clock::at(day, from);
    let secs = match changed {
        "to" => {
            let to = clock::read_time(&s(form, "to")).ok_or(vec![("to", "bad.time")])?;
            let end = clock::at(clock::shift(day, i64::from(to < from)), to);
            if to == from || end <= start {
                return Err(vec![("to", "bad.zero")]);
            }
            Some(end - start)
        }
        "length" => {
            let read = clock::read_length(&s(form, "length")).ok_or(vec![("length", "bad.length")])?;
            // The box does not show the seconds: the same words mean the same length.
            secs.filter(|was| ctx.dur(*was) == ctx.dur(read)).or(Some(read))
        }
        _ => secs,
    };
    Ok((start, secs))
}

/// An entry that is saved with the same start and length keeps its seconds. What the boxes say is compared, not the moment: when clocks go back an hour comes twice.
fn keep_seconds(was: Option<&Entry>, form: &Value, start: i64, secs: i64) -> i64 {
    let same = |e: &&Entry| clock::read_day(&s(form, "date")) == Some(e.day()) && clock::read_time(&s(form, "from")) == Some(clock::minute_of(e.start));
    was.filter(same).map_or(start, |e| if e.end == Some(e.start + secs) { e.start } else { clock::floor(e.start) })
}

/// A form while it is filled in: the boxes that follow from the changed one, and what is in the way.
pub fn check(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let was = args["id"].as_i64().map(|id| get(c, id)).transpose()?;
    let fitted = fit(ctx, args, args["secs"].as_i64(), args["changed"].as_str().unwrap_or_default());
    let (start, secs) = match fitted {
        Ok((start, Some(secs))) => (start, secs),
        other => {
            let bad = other.err().unwrap_or_else(|| vec![("length", "bad.no_length")]);
            let mut v = wrong(&bad);
            for k in ["date", "from", "to", "length", "secs"] {
                v[k] = args[k].clone();
            }
            v["next_day"] = json!(false);
            v["overlaps"] = json!([]);
            return Ok(v);
        }
    };
    let start = keep_seconds(was.as_ref(), args, start, secs);
    let mut v = span_json(ctx, start, secs);
    if args["changed"] == "length" {
        v["length"] = args["length"].clone();
    }
    let others = touching(c, ctx, start, start + secs, was.map(|e| e.id))?;
    let shown = others.iter().map(|e| {
        let end = e.end.unwrap_or(ctx.now);
        json!({ "name": e.name, "from": clock::hm(e.start), "to": clock::hm(end), "secs": end.min(start + secs) - e.start.max(start) })
    });
    v["overlaps"] = shown.collect();
    v["wrong"] = wrong(&limits(ctx, start, secs).into_iter().collect::<Vec<_>>())["wrong"].take();
    Ok(v)
}

/// Adds an entry, or changes one.
pub fn save(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let was = args["id"].as_i64().map(|id| get(c, id)).transpose()?;
    let subject_id = known(c, &args["subject_id"])?;
    let (start, secs) = match fit(ctx, args, args["secs"].as_i64(), "") {
        Err(bad) => return Ok(wrong(&bad)),
        Ok((_, None)) => return Ok(wrong(&[("length", "bad.no_length")])),
        Ok((start, Some(secs))) => (keep_seconds(was.as_ref(), args, start, secs), secs),
    };
    let unchanged = was.as_ref().is_some_and(|e| (e.start, e.end) == (start, Some(start + secs)));
    if let Some(bad) = limits(ctx, start, secs).filter(|_| !unchanged) {
        return Ok(wrong(&[bad]));
    }
    let id = match was {
        None => insert(c, subject_id, &s(args, "memo"), start, Some(start + secs), "manual")?,
        Some(e) => {
            let memo = clip(&s(args, "memo"), MEMO_MAX);
            c.execute(
                "UPDATE entries SET subject_id = ?2, memo = ?3, start_at = ?4, end_at = ?5 WHERE id = ?1",
                params![e.id, subject_id, memo, start, start + secs],
            )?;
            e.id
        }
    };
    db::bump(c)?;
    Ok(json!({ "entry": get(c, id)?.json(ctx.now), "overlap": overlap(c, ctx, (start, start + secs), Some(id), &[])? }))
}

/// Entries that fit all that is asked, the newest first. `subjects` holds ids, 0 for no subject; `text` is words of the memo.
pub fn find(c: &Connection, args: &Value) -> Out<Vec<Entry>> {
    let mut sql = format!("{FROM} WHERE e.end_at IS NOT NULL");
    let mut with: Vec<Box<dyn ToSql>> = vec![];
    for (k, after, test) in [("from", 0, "e.start_at >= ?"), ("to", 1, "e.start_at < ?")] {
        if let Some(day) = clock::read_day(&s(args, k)) {
            sql += &format!(" AND {test}");
            with.push(Box::new(clock::at(clock::shift(day, after), 0)));
        }
    }
    for (k, column) in [("subjects", "COALESCE(e.subject_id, 0)"), ("ids", "e.id")] {
        if args[k].as_array().is_some_and(|a| k == "ids" || !a.is_empty()) {
            sql += &format!(" AND {column} IN (SELECT value FROM json_each(?))");
            with.push(Box::new(args[k].to_string()));
        }
    }
    sql += " ORDER BY e.start_at DESC, e.id DESC";
    let words: Vec<String> = s(args, "text").to_lowercase().split_whitespace().map(String::from).collect();
    let all = db::all(c, &sql, params_from_iter(with), Entry::of)?;
    Ok(all.into_iter().filter(|e| words.iter().all(|w| e.memo.to_lowercase().contains(w))).collect())
}

pub fn list(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = find(c, args)?;
    let limit = args["limit"].as_u64().map_or(all.len(), |n| n as usize);
    let some: Vec<Value> = all.iter().take(limit).map(|e| e.json(ctx.now)).collect();
    Ok(json!({ "entries": some, "count": all.len(), "secs": all.iter().map(|e| e.secs(ctx.now)).sum::<i64>() }))
}

pub fn delete(c: &Connection, ids: &[i64]) -> Rpc {
    let gone = find(c, &json!({ "ids": ids }))?;
    for e in &gone {
        c.execute("DELETE FROM entries WHERE id = ?1", [e.id])?;
    }
    db::bump(c)?;
    Ok(json!({ "removed": gone.iter().map(Entry::raw).collect::<Vec<_>>() }))
}

pub fn restore(c: &Connection, removed: &Value) -> Rpc {
    let mut n = 0;
    for e in removed.as_array().into_iter().flatten() {
        if e["end"].is_null() && running(c)?.is_some() {
            return Err(user("error.other_running"));
        }
        n += c.execute(
            "INSERT OR IGNORE INTO entries (id, subject_id, memo, start_at, end_at, how, kept_at, sample, batch)
             VALUES (?1, (SELECT id FROM subjects WHERE id = ?2), ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                e["id"].as_i64(),
                e["subject_id"].as_i64(),
                e["memo"].as_str(),
                e["start"].as_i64(),
                e["end"].as_i64(),
                e["how"].as_str(),
                e["kept_at"].as_i64(),
                e["sample"].as_bool().unwrap_or(false),
                e["batch"].as_str().unwrap_or_default()
            ],
        )?;
    }
    db::bump(c)?;
    Ok(json!({ "n": n }))
}

/// The newest `most` days with entries, each with its entries in groups of the same subject and memo.
pub fn days(c: &Connection, ctx: &Ctx, most: usize) -> Out<(Vec<Value>, bool)> {
    let mut days: Vec<Vec<Entry>> = vec![];
    let mut more = false;
    let mut stmt = c.prepare_cached(&format!("{FROM} WHERE e.end_at IS NOT NULL ORDER BY e.start_at DESC, e.id DESC"))?;
    for e in stmt.query_map([], Entry::of)? {
        let e = e?;
        if let Some(day) = days.last_mut().filter(|d| d[0].day() == e.day()) {
            day.push(e);
        } else if days.len() < most {
            days.push(vec![e]);
        } else {
            more = true;
            break;
        }
    }
    Ok((days.iter().map(|d| day_json(ctx, d)).collect(), more))
}

fn day_json(ctx: &Ctx, day: &[Entry]) -> Value {
    let mut groups: Vec<Vec<&Entry>> = vec![];
    for e in day {
        match groups.iter_mut().find(|g| g[0].subject_id == e.subject_id && g[0].memo == e.memo) {
            Some(g) => g.push(e),
            None => groups.push(vec![e]),
        }
    }
    let secs = |of: &[&Entry]| of.iter().map(|e| e.secs(ctx.now)).sum::<i64>();
    let all: Vec<&Entry> = day.iter().collect();
    let groups = groups.iter().map(|g| {
        json!({ "subject_id": g[0].subject_id, "name": g[0].name, "color": g[0].color, "memo": g[0].memo, "secs": secs(g),
            "entries": g.iter().map(|e| e.json(ctx.now)).collect::<Vec<_>>() })
    });
    json!({ "date": day[0].day().to_string(), "secs": secs(&all), "overlap": overlap_of(&all, ctx.now), "groups": groups.collect::<Vec<_>>() })
}
