//! The meetings themselves: their state, what is left to do, registering, changing and deleting them, and their days for others.
use crate::check::Book;
use crate::rules::{self, KINDS, Rules};
use crate::sign::{self, Desk};
use crate::store::{self, Meeting, OF_MEETING, maybe, sql, yes};
use crate::util::{Ctx, date, flag, id, name, one_of, over, text, time};
use crate::dates;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::cmp::Reverse;

fn any(c: &Connection, table: &str, meeting: i64) -> Out<i64> {
    Ok(db::count(c, &format!("SELECT count(*) FROM {table} WHERE meeting = ?1"), [meeting])?)
}

/// Never chosen by hand: it follows from the records.
fn status(ctx: &Ctx, c: &Connection, m: &Meeting, signed: (i64, i64)) -> Out<&'static str> {
    let begun = m.date.as_ref().is_some_and(|d| *d < ctx.today || *d == ctx.today && m.time.as_ref().is_some_and(|t| *t <= ctx.now));
    Ok(if m.done && signed.1 > 0 && signed.0 == signed.1 {
        "signed"
    } else if m.done {
        "signing"
    } else if begun || any(c, "attends", m.id)? > 0 {
        "records"
    } else if m.notice.as_ref().is_some_and(|n| *n <= ctx.today) {
        "called"
    } else if any(c, "items", m.id)? > 0 {
        "calling"
    } else {
        "agenda"
    })
}

fn row(ctx: &Ctx, c: &Connection, m: &Meeting) -> Rpc {
    let (n, of) = sign::progress(c, m)?;
    Ok(json!({ "id": m.id, "kind": m.kind, "name": m.name, "date": m.date, "time": m.time, "place": m.place, "status": status(ctx, c, m, (n, of))?,
        "sample": m.sample, "open": m.open, "signed": { "n": n, "of": of }, "v": m.v }))
}

/// Those to come, the nearest first, then those without a day, then those that were, the latest first.
fn ordered(ctx: &Ctx, c: &Connection) -> Out<Vec<Meeting>> {
    let mut all = store::meetings(c, "", 0)?;
    all.sort_by_cached_key(|m| match &m.date {
        Some(d) if *d >= ctx.today => (0, dates::days(d).unwrap_or(0), m.time.clone(), Reverse(m.id)),
        None => (1, 0, None, Reverse(m.id)),
        Some(d) => (2, -dates::days(d).unwrap_or(0), None, Reverse(m.id)),
    });
    Ok(all)
}

pub fn state(ctx: &Ctx, c: &Connection) -> Rpc {
    let all = ordered(ctx, c)?;
    let rows = all.iter().map(|m| row(ctx, c, m)).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "rev": db::rev(c)?, "today": ctx.today, "sample": all.iter().any(|m| m.sample), "coop": { "name": rules::coop(c)?.name }, "meetings": rows }))
}

/// How much is left at each step, in the order of the steps.
fn left(desk: &Desk) -> Vec<(&'static str, i64)> {
    let todo = desk.todo();
    ["info", "members", "records", "check", "agenda", "accounts", "minutes", "sign"]
        .into_iter()
        .map(|step| (step, todo.iter().filter(|x| x.2 == step).map(|x| x.1).sum()))
        .filter(|x| x.1 > 0)
        .collect()
}

pub fn card(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::load(c, id(args, "id")?)?;
    let m = &book.meeting;
    let desk = Desk::new(ctx, c, &book)?;
    let mut out = row(ctx, c, m)?;
    let unsigned = out["signed"]["of"].as_i64().unwrap_or(0) - out["signed"]["n"].as_i64().unwrap_or(0);
    let next = match left(&desk).first() {
        _ if m.done && unsigned > 0 => ("sign", unsigned),
        Some(x) => *x,
        None if m.done => ("minutes", 0),
        None => ("sign", 0),
    };
    let known = !matches!(book.out.tally.why, Some("base" | "roster"));
    out["voters"] = json!(known.then_some(book.out.tally.voters));
    out["agenda"] = json!({ "first": desk.items.first().map(|i| &i["title"]), "more": desk.items.len().saturating_sub(1) });
    out["sign"] = json!({ "board": m.board(), "all": m.rules.sign_all, "members": m.rules.sign_members });
    out["signers_short"] = desk.json()["short"].clone();
    out["next"] = json!({ "step": next.0, "n": next.1 });
    Ok(out)
}

pub fn open(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::load(c, id(args, "id")?)?;
    let m = &book.meeting;
    let desk = Desk::new(ctx, c, &book)?;
    let mut previous = vec![];
    for p in store::meetings(c, "ORDER BY date DESC, id DESC", 0)?.iter().filter(|p| p.id != m.id && p.sample == m.sample) {
        let n = any(c, "members", p.id)?;
        if n > 0 {
            previous.push(json!({ "id": p.id, "name": p.name, "date": p.date, "n": n }));
        }
    }
    let more = json!({ "base_date": m.base, "notice_date": m.notice, "chair": m.chair, "clerk": m.clerk, "rules": m.rules.json(), "final": m.done, "failed": m.failed, "final_at": m.final_at, "previous": previous });
    let left: Map<String, Value> = left(&desk).into_iter().map(|(step, n)| (step.to_string(), json!(n))).collect();
    Ok(json!({ "rev": db::rev(c)?, "today": ctx.today, "meeting": over(&row(ctx, c, m)?, &more), "left": left, "tally": book.tally(), "notice": rules::notice(m) }))
}

fn fields(m: &Meeting) -> Value {
    json!({ "id": m.id, "v": m.v, "kind": m.kind, "name": m.name, "date": m.date, "time": m.time, "place": m.place, "base_date": m.base, "notice_date": m.notice, "chair": m.chair, "clerk": m.clerk, "open": m.open, "rules": m.rules.json() })
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let old = match args["id"].as_i64() {
        Some(of) => match store::meetings(c, "", of.max(1))?.pop() {
            Some(m) => Some(m),
            None => return Ok(json!({ "conflict": { "now": null } })),
        },
        None => None,
    };
    if let Some(m) = &old {
        if m.done {
            return Err(user("error.final"));
        }
        if args["v"].as_i64().is_some_and(|v| v != m.v) {
            return Ok(json!({ "conflict": { "now": fields(m) } }));
        }
    }
    let row = over(&old.as_ref().map_or(json!({}), fields), args);
    let kind = one_of(&row, "kind", &KINDS, "")?;
    if kind.is_empty() {
        return Err(user("error.kind"));
    }
    let (day, base, notice) = (date(&row, "date")?, date(&row, "base_date")?, date(&row, "notice_date")?);
    let after = |d: &Option<String>| d.as_ref().zip(day.as_ref()).is_some_and(|(d, day)| d > day);
    if after(&base) {
        return Err(user("error.base_late"));
    }
    if after(&notice) {
        return Err(user("error.notice_late"));
    }
    if let Some(m) = old.as_ref().filter(|m| m.board() != (kind == "board")) {
        for table in OF_MEETING {
            if any(c, table, m.id)? > 0 {
                return Err(user("error.kind_fixed"));
            }
        }
    }
    let had: Rules = match &old {
        Some(m) => m.rules.clone(),
        None => rules::coop(c)?.rules,
    };
    let rules = if args["rules"].is_null() { had } else { had.with(&args["rules"])? };
    let cols = [
        ("kind", sql(kind)),
        ("name", sql(&name(&row, "name")?)),
        ("date", maybe(&day)),
        ("time", maybe(&time(&row, "time")?)),
        ("place", sql(&text(&row, "place", 200)?)),
        ("base_date", maybe(&base)),
        ("notice_date", maybe(&notice)),
        ("chair", sql(&text(&row, "chair", 100)?)),
        ("clerk", sql(&text(&row, "clerk", 100)?)),
        ("open", yes(flag(&row, "open")?)),
        ("rules", sql(&rules.json().to_string())),
        ("v", store::number(Some(old.as_ref().map_or(1, |m| m.v + 1)))),
    ];
    let of = match &old {
        Some(m) => {
            store::update(c, "meetings", m.id, &cols)?;
            m.id
        }
        None => store::insert(c, "meetings", &cols)?,
    };
    db::bump(c)?;
    Ok(json!({ "id": of }))
}

/// How many rows go with a meeting.
pub fn weight(c: &Connection, meeting: i64) -> Out<i64> {
    OF_MEETING.iter().map(|t| any(c, t, meeting)).sum()
}

pub fn wipe(c: &Connection, meeting: i64) -> Out<()> {
    for table in OF_MEETING.iter().chain(&["undo"]) {
        c.execute(&format!("DELETE FROM {table} WHERE meeting = ?1"), [meeting])?;
    }
    store::delete(c, "meetings", meeting)
}

pub fn delete(c: &Connection, args: &Value) -> Rpc {
    let m = store::meeting(c, id(args, "id")?)?;
    wipe(c, m.id)?;
    db::bump(c)?;
    Ok(json!({}))
}

pub fn widget(ctx: &Ctx, c: &Connection) -> Rpc {
    let all = ordered(ctx, c)?;
    let real: Vec<&Meeting> = all.iter().filter(|m| !m.sample).collect();
    let from: Vec<&Meeting> = if real.is_empty() { all.iter().collect() } else { real };
    let coming = from.iter().find(|m| m.date.as_ref().is_some_and(|d| *d >= ctx.today));
    let mut found = coming.copied();
    if found.is_none() {
        for m in &from {
            let (n, of) = sign::progress(c, m)?;
            if !(m.done && of > 0 && n == of) {
                found = Some(m);
                break;
            }
        }
    }
    let Some(m) = found else { return Ok(json!({ "rev": db::rev(c)?, "meeting": null })) };
    let book = Book::of(c, m.clone())?;
    let desk = Desk::new(ctx, c, &book)?;
    let (n, of) = sign::progress(c, m)?;
    let t = &book.out.tally;
    let left = if m.done {
        if n < of { ("sign", n, of) } else { ("none", 0, 0) }
    } else if t.why.is_none() && t.open > 0 {
        ("review", t.open, 0)
    } else if t.settled() && !desk.confirmed() {
        ("confirm", 0, 0)
    } else {
        ("none", 0, 0)
    };
    let days = m.date.as_ref().and_then(|d| dates::between(&ctx.today, d));
    Ok(json!({ "rev": db::rev(c)?, "meeting": { "id": m.id, "name": m.name, "days": days, "date": m.date, "sample": m.sample, "left": { "code": left.0, "n": left.1, "of": left.2 } } }))
}

const DATES_TOP: usize = 500;

/// For other plugins: the days of the person's own meetings, and nothing about people.
pub fn days(c: &Connection, from: &str, to: &str) -> Rpc {
    let mut all = db::all(c, "SELECT id, kind, name, date, time, place FROM meetings WHERE sample = 0 AND date BETWEEN ?1 AND ?2 ORDER BY date, time IS NULL, time, id LIMIT ?3", (from, to, DATES_TOP as i64 + 1), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)?, "time": r.get::<_, Option<String>>(4)?, "place": r.get::<_, String>(5)? }))
    })?;
    let more = all.len() > DATES_TOP;
    all.truncate(DATES_TOP);
    Ok(json!({ "dates": all, "more": more }))
}
