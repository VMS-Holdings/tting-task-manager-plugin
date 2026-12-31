//! Stays aboard: who has a seat now, who follows, and the change itself.
use crate::book::{Book, Person, Stint, Vessel};
use crate::cx::{CARRY, Cx, undoable};
use crate::db::all;
use crate::rpc::{Bad, Out, Rpc, id, list, msg, s, user};
use crate::rules::{self, Day, Paper, RANKS, between, iso, iso_or, plus};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Rows of the past on one screen.
const PAST_TOP: usize = 1000;

// ---------- what must hold ----------
/// A stay, whom it follows, and its seat.
type Link = (i64, Option<i64>, (i64, String, i64));

/// Sets who follows whom: in each seat, everyone follows the one before.
pub fn relink(x: &Cx) -> Out<()> {
    let rows = all(
        x.c,
        "SELECT id, prev_id, vessel_id, rank, seat FROM stints WHERE vessel_id IS NOT NULL
         ORDER BY vessel_id, rank, seat, on_date, CASE status WHEN 'done' THEN 0 WHEN 'aboard' THEN 1 ELSE 2 END, id",
        [],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, (r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?))),
    )?;
    let mut last: Option<&Link> = None;
    let mut wrong = vec![];
    for r in &rows {
        let prev = last.filter(|l| l.2 == r.2).map(|l| l.0);
        if prev != r.1 {
            wrong.push((r.0, prev));
        }
        last = Some(r);
    }
    // Nobody follows two, not even for a moment.
    for (id, _) in &wrong {
        x.c.execute("UPDATE stints SET prev_id = NULL WHERE id = ?1", [id])?;
    }
    for (id, prev) in &wrong {
        x.c.execute("UPDATE stints SET prev_id = ?2 WHERE id = ?1", (id, prev))?;
    }
    Ok(())
}

fn seat_msg(s: &Stint, to: Option<Day>) -> Value {
    msg("bad.overlap_seat", json!({ "name": s.name, "from": iso(s.on), "to": iso_or(to) }))
}

pub fn person_msg(book: &Book, s: &Stint) -> Value {
    msg("bad.overlap_person", json!({ "name": s.name, "from": iso(s.on), "to": iso_or(book.end(s)), "vessel": s.vessel }))
}

pub struct Clash {
    /// The same person twice, not the same seat.
    pub person: bool,
    pub msg: Value,
}

/// The stay that shares days with this one: of the same person, or in the same seat.
pub fn clash(book: &Book, id: i64) -> Option<Clash> {
    let s = book.stint(id)?;
    let span = |o: &Stint| (o.on, book.end(o));
    // In one seat a stay without its own end stops where the next begins.
    let own = |o: &Stint| (o.on, o.off.or(o.due).or_else(|| book.next(o).map(|n| n.on)));
    if let Some(o) = s.person_id.and_then(|p| book.stints_of(p).find(|o| o.id != id && rules::overlap(span(o), span(s)))) {
        return Some(Clash { person: true, msg: person_msg(book, o) });
    }
    let same = s.vessel_id.map(|v| book.in_seat(v, &s.rank, s.seat)).unwrap_or_default();
    let two = |o: &Stint| o.is("aboard") && s.is("aboard");
    same.into_iter().find(|o| o.id != id && (two(o) || rules::overlap(own(o), own(s)))).map(|o| Clash { person: false, msg: seat_msg(o, own(o).1) })
}

/// What the person may decide to live with: papers that are missing or run out, another rank.
pub fn warnings(book: &Book, p: &Person, rank: &str, on: Day, due: Option<Day>) -> Vec<Value> {
    let mut out = vec![];
    if p.rank != rank {
        out.push(msg("warn.rank", json!({ "name": p.shown(), "rank": p.rank })));
    }
    let check = book.check(p.id, rank, on, book.assumed_end(p.id, on, due));
    for (t, state, e) in check.items.iter().filter(|i| i.1 != Paper::Ok) {
        out.push(msg(&format!("warn.{}", state.key()), json!({ "name": p.shown(), "type": book.type_name(*t), "date": iso_or(*e) })));
    }
    out
}

fn stale(x: &Cx, id: i64, rev: &Value) -> Out<Option<Value>> {
    x.stale("stints", id, rev, || one(x, &json!({ "id": id })))
}

/// The stay is no longer what this change is for.
fn other_status(x: &Cx, id: i64) -> Rpc {
    Ok(json!({ "ok": false, "conflict": { "gone": false, "now": one(x, &json!({ "id": id }))?, "fields": ["status"] } }))
}

/// Links, reads again and looks whether these stays can be. `field` is where the message goes.
fn settle(x: &Cx, ids: &[i64], field: &str) -> Out<Result<Book, Value>> {
    relink(x)?;
    let book = Book::load(x)?;
    for id in ids {
        if let Some(c) = clash(&book, *id) {
            let mut bad = Bad::default();
            bad.0.insert(field.to_string(), c.msg);
            return Ok(Err(bad.answer()));
        }
    }
    Ok(Ok(book))
}

fn saved(x: &Cx, id: i64) -> Rpc {
    Ok(json!({ "ok": true, "id": id, "rev": x.rev("stints", id)? }))
}

pub fn cols(p: &Person, v: &Vessel, rank: &str, seat: i64, on: Day, due: Option<Day>, status: &str) -> Vec<(&'static str, Value)> {
    vec![
        ("person_id", json!(p.id)),
        ("person_name", json!(p.shown())),
        ("person_code", json!(p.code)),
        ("agency", json!(p.agency)),
        ("vessel_id", json!(v.id)),
        ("vessel_name", json!(v.name)),
        ("rank", json!(rank)),
        ("seat", json!(seat)),
        ("on_date", json!(iso(on))),
        ("due", iso_or(due)),
        ("status", json!(status)),
        // Made-up people on a made-up ship go with the sample.
        ("sample", json!(p.sample && v.sample)),
    ]
}

fn moved(x: &Cx, stint: i64, date: Day, kind: &str) -> Out<()> {
    let sample = crate::db::count(x.c, "SELECT sample FROM stints WHERE id = ?1", [stint])?;
    x.insert(
        "moves",
        &[("stint_id", json!(stint)), ("date", json!(iso(date))), ("kind", json!(kind)), ("batch", json!(x.token())), ("sample", json!(sample))],
    )?;
    Ok(())
}

// ---------- who follows ----------
pub struct Seat {
    pub vessel_id: i64,
    pub rank: String,
    pub seat: i64,
}

impl Seat {
    pub fn read(args: &Value) -> Self {
        Seat { vessel_id: args["vessel_id"].as_i64().unwrap_or(0), rank: s(args, "rank"), seat: args["seat"].as_i64().unwrap_or(1) }
    }
    pub fn key(&self) -> String {
        format!("{}-{}-{}", self.vessel_id, self.rank, self.seat)
    }
    pub fn there(&self, book: &Book) -> bool {
        self.seat >= 1 && self.seat <= book.seats(self.vessel_id, &self.rank)
    }
}

/// Puts a person in a seat from a day on, after `prev`. The day the one before leaves moves to it when it is later or not set.
fn follow(x: &Cx, book: &Book, seat: &Seat, (prev, edit): (Option<&Stint>, Option<i64>), p: &Person, (on, due): (Day, Option<Day>)) -> Out<i64> {
    let v = book.vessel(seat.vessel_id).ok_or_else(|| user("error.gone"))?;
    if let Some(prev) = prev.filter(|p| !p.is("done") && p.due.is_none_or(|d| d > on)) {
        x.set("stints", prev.id, &[("due", json!(iso(on)))])?;
    }
    let cols = cols(p, v, &seat.rank, seat.seat, on, due, "planned");
    match edit {
        Some(id) => x.set("stints", id, &cols).map(|()| id),
        None => x.insert("stints", &cols),
    }
}

/// The one in this seat who would go on without an end past `on`.
fn endless<'b>(book: &'b Book, seat: &Seat, on: Day, except: Option<i64>) -> Option<&'b Stint> {
    let open =
        |s: &&Stint| !s.is("done") && s.on <= on && s.due.is_none() && Some(s.id) != except && book.next(s).is_none_or(|n| Some(n.id) == except);
    book.in_seat(seat.vessel_id, &seat.rank, seat.seat).into_iter().find(open)
}

pub fn set_next(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let edit = args["next_id"].as_i64();
    if let Some(answer) = edit.map(|n| stale(x, n, &args["next_rev"])).transpose()?.flatten() {
        return Ok(answer);
    }
    let editing = edit.and_then(|n| book.stint(n));
    let before = args["stint_id"].as_i64();
    if let Some(answer) = before.map(|p| stale(x, p, &args["rev"])).transpose()?.flatten() {
        return Ok(answer);
    }
    let prev = before.and_then(|p| book.stint(p)).or_else(|| editing.and_then(|n| book.prev(n)).filter(|p| !p.is("done")));
    if editing.is_some_and(|n| !n.is("planned")) || (edit.is_none() && prev.is_some_and(|p| book.next(p).is_some())) {
        let now = one(x, &json!({ "id": edit.or(before) }))?;
        return Ok(json!({ "ok": false, "conflict": { "gone": false, "now": now, "fields": [if edit.is_some() { "status" } else { "next" }] } }));
    }
    let seat = match editing.or(prev) {
        Some(p) => Seat { vessel_id: p.vessel_id.ok_or_else(|| user("error.gone"))?, rank: p.rank.clone(), seat: p.seat },
        None => Seat::read(args),
    };
    let mut bad = Bad::default();
    let on = bad.day(args, "on").flatten();
    let due = bad.day(args, "due").flatten();
    let person = args["person_id"].as_i64().and_then(|p| book.person(p));
    if person.is_none() {
        bad.add("person_id", "bad.required", json!({}));
    }
    if on.is_none() {
        bad.add("on", "bad.required", json!({}));
    }
    if !seat.there(&book) {
        bad.add("seat", "bad.seat", json!({}));
    }
    if on.zip(prev).is_some_and(|(on, p)| on < p.on) {
        bad.add("on", "bad.before_on", json!({}));
    }
    if on.zip(due).is_some_and(|(on, due)| due < on) {
        bad.add("due", "bad.before_on", json!({}));
    }
    let (true, Some(on), Some(p)) = (bad.clear(), on, person) else { return Ok(bad.answer()) };
    if let Some(o) = prev.is_none().then(|| endless(&book, &seat, on, edit)).flatten() {
        bad.0.insert("on".into(), seat_msg(o, None));
        return Ok(bad.answer());
    }
    let warnings = warnings(&book, p, &seat.rank, on, due);
    if !warnings.is_empty() && args["force"] != true {
        return Ok(json!({ "ok": false, "warnings": warnings }));
    }
    let id = follow(x, &book, &seat, (prev, edit), p, (on, due))?;
    let book = match look(x, id)? {
        Ok(book) => book,
        Err(answer) => return Ok(answer),
    };
    let mut out = saved(x, id)?;
    out["gap"] = book.next_json(book.stint(id))["gap"].clone();
    Ok(out)
}

/// Links and checks a new or changed plan: a clash of the person goes under the person, one of the seat under the day.
fn look(x: &Cx, id: i64) -> Out<Result<Book, Value>> {
    relink(x)?;
    let book = Book::load(x)?;
    let Some(c) = clash(&book, id) else { return Ok(Ok(book)) };
    let mut bad = Bad::default();
    bad.0.insert(if c.person { "person_id" } else { "on" }.into(), c.msg);
    Ok(Err(bad.answer()))
}

pub fn clear_next(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = stale(x, id, &args["rev"])? {
        return Ok(answer);
    }
    if !Book::load(x)?.must_stint(id)?.is("planned") {
        return other_status(x, id);
    }
    x.delete("stints", id)?;
    relink(x)?;
    Ok(json!({ "ok": true }))
}

/// Saves every line of a plan or none of them.
pub fn save_plan(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let items = list(args, "items");
    if items.is_empty() {
        return Err(user("error.failed"));
    }
    let mut changed: Vec<String> = vec![];
    let mut bad = serde_json::Map::new();
    let mut made: Vec<(i64, String)> = vec![];
    for i in items {
        let seat = Seat::read(i);
        let key = seat.key();
        let prev = i["stint_id"].as_i64();
        let holder = book.holder(seat.vessel_id, &seat.rank, seat.seat);
        let same = match prev {
            Some(p) => holder.is_some_and(|h| h.id == p && i["rev"].as_i64().is_none_or(|r| r == h.rev) && book.next(h).is_none()),
            None => holder.is_none() && !book.in_seat(seat.vessel_id, &seat.rank, seat.seat).iter().any(|s| s.is("planned")),
        };
        if !same || !seat.there(&book) || made.iter().any(|m| m.1 == key) {
            changed.push(key);
            continue;
        }
        let mut b = Bad::default();
        let (on, due) = (b.day(i, "on").flatten(), b.day(i, "due").flatten());
        if on.is_none() {
            b.add("on", "bad.date", json!({}));
        }
        if on.is_some_and(|on| due.is_some_and(|d| d < on) || holder.is_some_and(|h| on < h.on)) {
            b.add("on", "bad.before_on", json!({}));
        }
        let person = i["person_id"].as_i64().and_then(|p| book.person(p));
        if person.is_none() {
            b.add("person_id", "bad.required", json!({}));
        }
        match (b.0.into_iter().next(), on, person) {
            (None, Some(on), Some(p)) => made.push((follow(x, &book, &seat, (holder, None), p, (on, due))?, key)),
            (problem, ..) => {
                bad.insert(key, problem.map_or(Value::Null, |p| p.1));
            }
        }
    }
    if !changed.is_empty() {
        return Ok(json!({ "ok": false, "changed": changed }));
    }
    relink(x)?;
    let book = Book::load(x)?;
    for (id, key) in &made {
        if let Some(c) = clash(&book, *id) {
            bad.insert(key.clone(), c.msg);
        }
    }
    if !bad.is_empty() {
        return Ok(json!({ "ok": false, "bad": bad }));
    }
    Ok(json!({ "ok": true, "n": made.len() }))
}

// ---------- one stay ----------
/// Straight aboard, for somebody who is there already.
pub fn add(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let seat = Seat::read(args);
    let mut bad = Bad::default();
    let on = bad.day(args, "on").flatten();
    let due = bad.day(args, "due").flatten();
    let person = args["person_id"].as_i64().and_then(|p| book.person(p));
    let vessel = book.vessel(seat.vessel_id);
    if person.is_none() {
        bad.add("person_id", "bad.required", json!({}));
    }
    if vessel.is_none() {
        bad.add("vessel_id", "bad.required", json!({}));
    } else if !seat.there(&book) {
        bad.add("seat", "bad.seat", json!({}));
    }
    match on {
        None => bad.add("on", "bad.required", json!({})),
        Some(on) if on > x.today => bad.add("on", "bad.future", json!({})),
        Some(on) if due.is_some_and(|d| d < on) => bad.add("due", "bad.before_on", json!({})),
        _ => {}
    }
    let (true, Some(on), Some(p), Some(v)) = (bad.clear(), on, person, vessel) else { return Ok(bad.answer()) };
    if let Some(h) = book.holder(seat.vessel_id, &seat.rank, seat.seat) {
        bad.0.insert("seat".into(), seat_msg(h, book.end(h)));
        return Ok(bad.answer());
    }
    let warnings = warnings(&book, p, &seat.rank, on, due);
    if !warnings.is_empty() && args["force"] != true {
        return Ok(json!({ "ok": false, "warnings": warnings }));
    }
    let id = x.insert("stints", &cols(p, v, &seat.rank, seat.seat, on, due, "aboard"))?;
    moved(x, id, on, "on")?;
    match look(x, id)? {
        Ok(_) => saved(x, id),
        Err(answer) => Ok(answer),
    }
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = stale(x, id, &args["rev"])? {
        return Ok(answer);
    }
    let book = Book::load(x)?;
    let s = book.must_stint(id)?;
    let mut bad = Bad::default();
    let on = bad.day(args, "on").map(|d| {
        d.unwrap_or_else(|| {
            bad.add("on", "bad.required", json!({}));
            s.on
        })
    });
    let due = bad.day(args, "due");
    let (new_on, new_due) = (on.unwrap_or(s.on), due.unwrap_or(s.due));
    if !s.is("planned") && new_on > x.today {
        bad.add("on", "bad.future", json!({}));
    }
    if new_due.is_some_and(|d| d < new_on) {
        bad.add(if due.is_some() { "due" } else { "on" }, "bad.before_on", json!({}));
    }
    if s.off.is_some_and(|d| d < new_on) {
        bad.add("on", "bad.date", json!({}));
    }
    let prev = book.prev(s).filter(|p| !p.is("done"));
    if prev.is_some_and(|p| new_on < p.on) {
        bad.add("on", "bad.before_on", json!({}));
    }
    if !bad.clear() {
        return Ok(bad.answer());
    }
    if let Some(p) = prev.filter(|p| on.is_some() && p.due.is_none_or(|d| d > new_on)) {
        x.set("stints", p.id, &[("due", json!(iso(new_on)))])?;
    }
    x.set("stints", id, &[("on_date", json!(iso(new_on))), ("due", iso_or(new_due))])?;
    if on.is_some() && !s.is("planned") {
        for (mv, _) in
            all(x.c, "SELECT id, 0 FROM moves WHERE stint_id = ?1 AND kind = 'on'", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
        {
            x.set("moves", mv, &[("date", json!(iso(new_on)))])?;
        }
    }
    let field = if due.is_some_and(|d| d != s.due) && on.is_none_or(|d| d == s.on) { "due" } else { "on" };
    match settle(x, &[id], field)? {
        Ok(_) => saved(x, id),
        Err(answer) => Ok(answer),
    }
}

/// The cell of the list. When the one who follows comes earlier, it asks before it moves that day too.
pub fn set_due(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = stale(x, id, &args["rev"])? {
        return Ok(answer);
    }
    let book = Book::load(x)?;
    let s = book.must_stint(id)?;
    let mut bad = Bad::default();
    let due = bad.day(args, "due").flatten();
    if due.is_some_and(|d| d < s.on) {
        bad.add("due", "bad.before_on", json!({}));
    }
    if !bad.clear() {
        return Ok(bad.answer());
    }
    let mut ids = vec![id];
    if let Some((d, n)) = due.zip(book.next(s)).filter(|(d, n)| *d > n.on && n.is("planned")) {
        if args["move_next"] != true {
            return Ok(json!({ "ok": false, "ask": { "kind": "move_next", "next_on": iso(n.on) } }));
        }
        if n.due.is_some_and(|e| e < d) {
            bad.0.insert("due".into(), seat_msg(n, n.due));
            return Ok(bad.answer());
        }
        x.set("stints", n.id, &[("on_date", json!(iso(d)))])?;
        ids.push(n.id);
    }
    x.set("stints", id, &[("due", iso_or(due))])?;
    match settle(x, &ids, "due")? {
        Ok(_) => saved(x, id),
        Err(answer) => Ok(answer),
    }
}

/// The day something really happened.
fn real_day(x: &Cx, args: &Value) -> Result<Day, Value> {
    let mut bad = Bad::default();
    match bad.day(args, "date").flatten() {
        Some(d) if d <= x.today => return Ok(d),
        Some(_) => bad.add("date", "bad.future", json!({})),
        None => bad.add("date", "bad.date", json!({})),
    }
    Err(bad.answer())
}

/// Still on another ship, whatever was planned.
fn elsewhere<'b>(book: &'b Book, s: &Stint) -> Option<&'b Stint> {
    book.aboard(s.person_id?).filter(|o| o.id != s.id)
}

fn board_one(x: &Cx, book: &Book, s: &Stint, date: Day) -> Out<Option<Value>> {
    if let Some(o) = elsewhere(book, s) {
        return Ok(Some(person_msg(book, o)));
    }
    // A plan whose last day has passed says nothing about when this stay ends.
    let due = s.due.filter(|d| *d >= date);
    x.set("stints", s.id, &[("on_date", json!(iso(date))), ("due", iso_or(due)), ("status", json!("aboard"))])?;
    moved(x, s.id, date, "on")?;
    Ok(None)
}

fn leave_one(x: &Cx, s: &Stint, date: Day) -> Out<()> {
    x.set("stints", s.id, &[("off_date", json!(iso(date))), ("status", json!("done"))])?;
    moved(x, s.id, date, "off")
}

pub fn sign_on(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = stale(x, id, &args["rev"])? {
        return Ok(answer);
    }
    let date = match real_day(x, args) {
        Ok(d) => d,
        Err(answer) => return Ok(answer),
    };
    let book = Book::load(x)?;
    let s = book.must_stint(id)?;
    if !s.is("planned") {
        return other_status(x, id);
    }
    let mut bad = Bad::default();
    if let Some(h) = s.vessel_id.and_then(|v| book.holder(v, &s.rank, s.seat)) {
        bad.0.insert("date".into(), seat_msg(h, h.due));
        return Ok(bad.answer());
    }
    if let Some(m) = board_one(x, &book, s, date)? {
        bad.0.insert("date".into(), m);
        return Ok(bad.answer());
    }
    match settle(x, &[id], "date")? {
        Ok(_) => saved(x, id),
        Err(answer) => Ok(answer),
    }
}

pub fn sign_off(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    if let Some(answer) = stale(x, id, &args["rev"])? {
        return Ok(answer);
    }
    let date = match real_day(x, args) {
        Ok(d) => d,
        Err(answer) => return Ok(answer),
    };
    let book = Book::load(x)?;
    let s = book.must_stint(id)?;
    if !s.is("aboard") {
        return other_status(x, id);
    }
    if date < s.on {
        return Ok(Bad::one("date", "bad.before_on", json!({})));
    }
    leave_one(x, s, date)?;
    let mut ids = vec![id];
    // Nobody can have followed before the seat was free.
    if let Some(n) = book.next(s).filter(|n| n.is("planned") && n.on < date) {
        x.set("stints", n.id, &[("on_date", json!(iso(date))), ("due", iso_or(n.due.filter(|d| *d >= date)))])?;
        ids.push(n.id);
    }
    match settle(x, &ids, "date")? {
        Ok(_) => saved(x, id),
        Err(answer) => Ok(answer),
    }
}

/// The change of crew: the ones before leave and the ones who follow are aboard, all of them or none.
pub fn carry_out(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let items = list(args, "items");
    if items.is_empty() {
        return Err(user("error.failed"));
    }
    let mut changed = vec![];
    let mut pairs: Vec<(&Stint, Option<&Stint>)> = vec![];
    for i in items {
        let next = i["stint_id"].as_i64().and_then(|n| book.stint(n)).filter(|n| n.is("planned") && i["rev"].as_i64().is_none_or(|r| r == n.rev));
        let prev = next.and_then(|n| book.prev(n)).filter(|p| p.is("aboard"));
        let same = next.is_some() && i["prev_rev"].as_i64().is_none_or(|r| prev.is_some_and(|p| p.rev == r));
        match next.filter(|_| same) {
            Some(n) if pairs.iter().all(|p| p.0.id != n.id) => pairs.push((n, prev)),
            Some(_) => {}
            None => changed.push(i["stint_id"].clone()),
        }
    }
    if !changed.is_empty() {
        return Ok(json!({ "ok": false, "changed": changed }));
    }
    let date = match real_day(x, args) {
        Ok(d) => d,
        Err(answer) => return Ok(answer),
    };
    if pairs.iter().any(|(_, prev)| prev.is_some_and(|p| date < p.on)) {
        return Ok(Bad::one("date", "bad.before_on", json!({})));
    }
    x.as_carry();
    for prev in pairs.iter().filter_map(|p| p.1) {
        leave_one(x, prev, date)?;
    }
    let ashore = Book::load(x)?;
    let mut bad = Bad::default();
    for (n, _) in &pairs {
        let holder = n.vessel_id.and_then(|v| ashore.holder(v, &n.rank, n.seat));
        let problem = match holder {
            Some(h) => Some(seat_msg(h, h.due)),
            None => board_one(x, &ashore, n, date)?,
        };
        if let Some(m) = problem {
            bad.0.insert("date".into(), m);
            return Ok(bad.answer());
        }
    }
    let ids: Vec<i64> = pairs.iter().flat_map(|(n, p)| [Some(n.id), p.map(|p| p.id)]).flatten().collect();
    match settle(x, &ids, "date")? {
        Ok(_) => Ok(json!({ "ok": true, "n": pairs.len() })),
        Err(answer) => Ok(answer),
    }
}

// ---------- the list ----------
pub fn board(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let (vessel, rank) = (args["vessel"].as_i64(), args["rank"].as_str().filter(|r| !r.is_empty()));
    let alone: HashSet<i64> = alone(&book, AHEAD).iter().map(|a| a.1.id).collect();
    let mut no = 0;
    let mut rows = vec![];
    for v in book.vessels.iter().filter(|v| vessel.is_none_or(|id| id == v.id)) {
        for (r, seat, seats) in book.seat_list(v.id) {
            if rank.is_some_and(|x| x != r) {
                continue;
            }
            no += 1;
            let all = book.in_seat(v.id, r, seat);
            let now = all.iter().find(|s| s.is("aboard")).copied();
            let next = now.map_or_else(|| all.iter().find(|s| s.is("planned")).copied(), |s| book.next(s));
            let left = all.iter().rev().find(|s| s.is("done")).and_then(|s| s.off);
            let stint = now.map(|s| json!({ "id": s.id, "rev": s.rev, "person_id": s.person_id, "code": s.code, "name": s.name, "agency": s.agency, "on": iso(s.on), "due": iso_or(s.due), "end": iso_or(book.end(s)), "late": book.late(s), "alone": alone.contains(&s.id) }));
            rows.push(json!({ "no": no, "vessel_id": v.id, "vessel": v.name, "rank": r, "seat": seat, "seats": seats, "stint": stint, "next": book.next_json(next), "vacant_from": if now.is_none() { iso_or(left) } else { Value::Null } }));
        }
    }
    Ok(json!({ "rows": rows }))
}

pub fn one(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let s = book.must_stint(id(args, "id")?)?;
    let prev = book.prev(s).map(|p| json!({ "name": p.name, "on": iso(p.on), "off": iso_or(book.end(p)) }));
    let days = if s.is("planned") { None } else { Some(rules::days_aboard(s.on, s.off.unwrap_or(x.today))) };
    let check = book.check_stint(s).filter(|_| !s.is("done")).map(|c| book.check_json(&c));
    Ok(json!({
        "id": s.id, "rev": s.rev, "person_id": s.person_id, "code": s.code, "name": s.name, "agency": s.agency, "vessel_id": s.vessel_id, "vessel": s.vessel,
        "rank": s.rank, "seat": s.seat, "seats": s.vessel_id.map_or(1, |v| book.seats(v, &s.rank)).max(s.seat), "on": iso(s.on), "due": iso_or(s.due), "off": iso_or(s.off), "status": s.status,
        "end": iso_or(book.end(s)), "days": days, "late": book.late(s), "contract_end": iso_or(s.person_id.and_then(|p| book.contract_end(p, s.on))),
        "next": book.next_json(book.next(s)), "prev": prev, "check": check,
    }))
}

// ---------- the bars ----------
/// The bars and the gaps of one seat on a table that starts at `table.0` and has `table.1` days.
pub fn lane(book: &Book, all: &[&Stint], table: (Day, i64), color: &mut usize) -> (Vec<Value>, Vec<Value>) {
    let (mut bars, mut gaps) = (vec![], vec![]);
    let mut hole = |from: Day, to: Option<Day>| {
        if let Some((left, days)) = rules::cut(table, from, to).filter(|c| c.1 > 0) {
            gaps.push(json!({ "from": iso(from), "to": iso_or(to), "left": left, "days": days, "length": to.map(|t| between(from, t)) }));
        }
    };
    if all.is_empty() {
        hole(book.today, None);
    }
    // Where the bar before is drawn to. `None`: to the edge.
    let mut edge: Option<Option<Day>> = None;
    for s in all {
        let late = book.late(s);
        let end = book.end(s);
        let drawn = if late > 0 { Some(book.today) } else { end };
        let start = match edge.flatten() {
            Some(e) if e > s.on => e,
            _ => s.on,
        };
        if let Some(e) = edge.flatten().filter(|e| *e < start) {
            hole(e, Some(start));
        }
        if let Some((left, days)) = rules::cut(table, start, drawn.map(|d| d.max(start))) {
            bars.push(json!({ "stint_id": s.id, "person_id": s.person_id, "name": s.name, "status": s.status, "on": iso(s.on), "end": iso_or(end), "left": left, "days": days, "late": late, "color": *color % 7 }));
            *color += 1;
        }
        edge = Some(drawn.map(|d| d.max(start)));
    }
    if let Some(Some(e)) = edge {
        hole(e, None);
    }
    (bars, gaps)
}

pub fn chart(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let year = args["year"].as_i64().filter(|y| (1950..=2150).contains(y)).unwrap_or_else(|| i64::from(chrono::Datelike::year(&x.today))) as i32;
    let table = rules::years(year);
    let frame = |v: Option<&Vessel>, rows: Vec<Value>| json!({ "vessel_id": v.map(|v| v.id), "vessel": v.map(|v| &v.name), "year": year, "from": iso(table.0), "days": table.1, "today": iso(x.today), "today_left": between(table.0, x.today), "rows": rows });
    let vessel = match args["vessel"].as_i64() {
        Some(id) => Some(book.vessel(id).ok_or_else(|| user("error.gone"))?),
        None => book.vessels.first(),
    };
    let Some(v) = vessel else { return Ok(frame(None, vec![])) };
    let mut color = 0;
    let rows = book
        .seat_list(v.id)
        .into_iter()
        .filter(|s| args["all"] == true || s.1 == 1)
        .map(|(rank, seat, seats)| {
            let (bars, gaps) = lane(&book, &book.in_seat(v.id, rank, seat), table, &mut color);
            json!({ "rank": rank, "seat": seat, "seats": seats, "bars": bars, "gaps": gaps })
        })
        .collect();
    Ok(frame(Some(v), rows))
}

// ---------- what is behind ----------
/// The latest change of crew that can still be taken back.
pub fn last_carry(x: &Cx) -> Rpc {
    let found = all(
        x.c,
        "SELECT m.batch, MAX(m.date), MIN(s.vessel_name), SUM(m.kind = 'on') FROM moves m JOIN stints s ON s.id = m.stint_id WHERE m.batch LIKE ?1 GROUP BY m.batch ORDER BY MAX(m.id) DESC LIMIT 20",
        [format!("{CARRY}%")],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)),
    )?;
    for (token, date, vessel, n) in found {
        if undoable(x.c, &token)? {
            return Ok(json!({ "token": token, "date": date, "vessel": vessel, "n": n }));
        }
    }
    Ok(Value::Null)
}

pub fn past(x: &Cx, args: &Value) -> Rpc {
    let book = Book::load(x)?;
    let (vessel, rank, year, q) = (args["vessel"].as_i64(), s(args, "rank"), args["year"].as_i64(), crate::words::plain(&s(args, "q")));
    let fits = |s: &&Stint| {
        s.off.is_some_and(|d| year.is_none_or(|y| i64::from(chrono::Datelike::year(&d)) == y))
            && vessel.is_none_or(|v| s.vessel_id == Some(v))
            && (rank.is_empty() || s.rank == rank)
            && (q.is_empty() || crate::words::plain(&s.name).contains(&q) || s.code.to_lowercase().contains(&q))
    };
    let mut found: Vec<&Stint> = book.stints.iter().filter(fits).collect();
    found.sort_by_key(|s| (std::cmp::Reverse(s.off), rules::rank_at(&s.rank), s.seat, s.id));
    let row = |s: &&Stint| {
        let seats = s.vessel_id.map_or(1, |v| book.seats(v, &s.rank)).max(s.seat);
        json!({ "stint_id": s.id, "vessel": s.vessel, "rank": s.rank, "seat": s.seat, "seats": seats, "name": s.name, "code": s.code, "on": iso(s.on), "off": iso_or(s.off), "days": s.off.map(|d| rules::days_aboard(s.on, d)), "next_name": book.next(s).map(|n| &n.name) })
    };
    Ok(json!({ "rows": found.iter().take(PAST_TOP).map(row).collect::<Vec<_>>(), "last": last_carry(x)? }))
}

// ---------- the changes ahead ----------
/// Planned stays by ship and day, the nearest first.
pub fn groups(book: &Book, vessel: Option<i64>) -> Vec<Value> {
    let mut plans: Vec<&Stint> =
        book.stints.iter().filter(|s| s.is("planned") && s.vessel_id.is_some() && vessel.is_none_or(|v| s.vessel_id == Some(v))).collect();
    let place = |s: &Stint| book.vessels.iter().position(|v| Some(v.id) == s.vessel_id);
    plans.sort_by_key(|s| (s.on, place(s), rules::rank_at(&s.rank), s.seat));
    let mut out: Vec<Value> = vec![];
    for part in plans.chunk_by(|a, b| a.on == b.on && a.vessel_id == b.vessel_id) {
        // Someone who leaves this ship in the same change is free for another seat.
        let leaving: HashSet<i64> = part.iter().filter_map(|s| s.prev).collect();
        let items: Vec<Value> = part
            .iter()
            .map(|s| {
                let off = book.prev(s).filter(|p| p.is("aboard"));
                let blocked = elsewhere(book, s).filter(|o| !leaving.contains(&o.id)).map(|o| &o.vessel);
                json!({ "stint_id": s.id, "rev": s.rev, "rank": s.rank, "seat": s.seat, "seats": s.vessel_id.map_or(1, |v| book.seats(v, &s.rank)),
                    "off": off.map(|p| json!({ "id": p.id, "rev": p.rev, "name": p.name, "on": iso(p.on) })),
                    "on": { "person_id": s.person_id, "name": s.name, "agency": s.agency, "due": iso_or(s.due) }, "blocked": blocked })
            })
            .collect();
        out.push(json!({ "vessel_id": part[0].vessel_id, "vessel": part[0].vessel, "on": iso(part[0].on), "left": between(book.today, part[0].on), "n": items.len(), "items": items }));
    }
    out
}

/// How far ahead a seat that nobody follows in is pointed out.
pub const AHEAD: i64 = 60;

/// Who leaves within `days` with nobody after them, the first ones first. Late ones count.
pub fn alone(book: &Book, days: i64) -> Vec<(Day, &Stint)> {
    let until = plus(book.today, days);
    let leaves = |s: &'_ Stint| book.end(s).filter(|e| s.is("aboard") && s.vessel_id.is_some() && *e <= until && book.next(s).is_none());
    let mut out: Vec<(Day, &Stint)> = book.stints.iter().filter_map(|s| Some((leaves(s)?, s))).collect();
    let place = |s: &Stint| book.vessels.iter().position(|v| Some(v.id) == s.vessel_id);
    out.sort_by_key(|(e, s)| (*e, place(s), rules::rank_at(&s.rank), s.seat));
    out
}

/// The same by ship and day, as `groups` has the planned ones.
pub fn alone_groups(book: &Book, days: i64) -> Vec<Value> {
    let group = |g: &[(Day, &Stint)]| json!({ "vessel_id": g[0].1.vessel_id, "vessel": g[0].1.vessel, "on": iso(g[0].0), "left": between(book.today, g[0].0), "n": g.len(), "stint_id": g[0].1.id });
    alone(book, days).chunk_by(|a, b| a.0 == b.0 && a.1.vessel_id == b.1.vessel_id).map(group).collect()
}

/// Seats that change within `days`: somebody leaves, or somebody comes to a vacant one. Late ones count.
pub fn turning(book: &Book, days: i64) -> usize {
    let until = plus(book.today, days);
    let leaves = book.stints.iter().filter(|s| s.is("aboard") && book.end(s).is_some_and(|e| e <= until)).count();
    let comes = book.stints.iter().filter(|s| s.is("planned") && s.on <= until && book.prev(s).is_none_or(|p| p.is("done"))).count();
    leaves + comes
}

/// How many there are of each rank in use, to make room for people who are read in.
pub fn free_seat(book: &Book, vessel: i64, rank: &str, on: Day, due: Option<Day>, taken: &HashSet<String>) -> Result<i64, Value> {
    let seats = book.seats(vessel, rank);
    if seats == 0 || !RANKS.iter().any(|r| r.0 == rank) {
        return Err(msg("bad.seat", json!({})));
    }
    let mut problem = Value::Null;
    for seat in 1..=seats {
        if taken.contains(&format!("{vessel}-{rank}-{seat}")) {
            continue;
        }
        let new = (on, due);
        match book.in_seat(vessel, rank, seat).into_iter().find(|s| rules::overlap((s.on, book.end(s)), new)) {
            None => return Ok(seat),
            Some(s) => problem = seat_msg(s, book.end(s)),
        }
    }
    Err(if problem.is_null() { msg("bad.seat", json!({})) } else { problem })
}
