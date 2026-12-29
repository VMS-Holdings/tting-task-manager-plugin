//! What can be done to goals and money. The screen and the tools both go through here.
use crate::amount::{CURRENCIES, TOP};
use crate::app::App;
use crate::cal::Month;
use crate::goals::{self, Book, KINDS, MEMO_MAX, MOST, NAME_MAX, clip, wrong};
use crate::ledger::{self, New, Place};
use crate::rpc::{Out, Rpc, user};
use crate::{day, db};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

/// One save. Everything written through it shares one batch, so it is one line in the records and one undo.
pub struct Act<'a> {
    pub app: &'a App,
    pub c: &'a Connection,
    pub batch: String,
}

impl Act<'_> {
    pub fn book(&self) -> Out<Book> {
        self.app.book(self.c)
    }

    pub fn put(&self, kind: &str, from: Place, to: Place, amount: i64, memo: &str) -> Out<()> {
        let day = day::write(self.app.today());
        ledger::put(self.c, &New { batch: &self.batch, day: &day, kind, from, to, amount, memo, sample: false })
    }

    fn start(&self, id: i64, amount: i64) -> Out<()> {
        self.put("start", Place::Out, Place::Goal(id), amount, "")
    }
}

pub struct Fields {
    pub name: String,
    pub kind: String,
    pub target: i64,
    pub due: Option<Month>,
    pub monthly: Option<i64>,
    pub memo: String,
    pub start: i64,
}

impl Fields {
    pub fn read(v: &Value, now: Month) -> Out<Self> {
        let kind = v["kind"].as_str().filter(|k| KINDS.contains(k)).unwrap_or("other");
        if let Some(key) = ["name", "target", "due", "monthly", "start"].iter().find_map(|f| wrong(f, &v[*f], now)) {
            return Err(user(key));
        }
        let due = v["due"].as_str().and_then(Month::read);
        Ok(Fields {
            name: clip(v["name"].as_str().unwrap_or_default(), NAME_MAX),
            kind: kind.into(),
            target: v["target"].as_i64().unwrap_or(0),
            due,
            monthly: v["monthly"].as_i64().filter(|_| due.is_none()),
            memo: clip(v["memo"].as_str().unwrap_or_default(), MEMO_MAX),
            start: v["start"].as_i64().unwrap_or(0),
        })
    }
}

pub fn insert(act: &Act, f: &Fields, sample: bool) -> Out<i64> {
    act.c.execute(
        "INSERT INTO goals (name, kind, target, due, monthly, memo, pos, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, (SELECT coalesce(max(pos), 0) + 1 FROM goals), ?7)",
        params![f.name, f.kind, f.target, f.due.map(|d| d.to_string()), f.monthly, f.memo, sample],
    )?;
    Ok(act.c.last_insert_rowid())
}

/// All goals or none, with the money set aside and the monthly amount written in the same text.
pub fn add(act: &Act, items: &[Value], capacity: Option<i64>, pool: Option<i64>) -> Rpc {
    let book = act.book()?;
    let fields = items.iter().map(|i| Fields::read(i, book.now)).collect::<Out<Vec<_>>>()?;
    if fields.is_empty() && capacity.is_none() && pool.is_none() {
        return Err(user("error.nothing"));
    }
    if book.active().count() + fields.len() > MOST {
        return Err(user("error.goals_full"));
    }
    let mut ids = vec![];
    for f in &fields {
        let id = insert(act, f, false)?;
        act.start(id, f.start)?;
        ids.push(id);
    }
    if let Some(amount) = pool.filter(|n| *n > 0) {
        book.can_take(Place::Pool, amount)?;
        act.put("in", Place::Out, Place::Pool, amount, "")?;
    }
    if let Some(amount) = capacity {
        set_capacity(act, Some(amount))?;
    }
    Ok(json!({ "ids": ids }))
}

/// `fields` holds only what the person changed. When `seen` is given and a field was changed elsewhere to something else, nothing is saved.
pub fn update(act: &Act, id: i64, fields: &Map<String, Value>, seen: Option<&Value>) -> Rpc {
    let book = act.book()?;
    let g = book.live(id)?;
    let changed: Vec<(&str, &Value)> = fields.iter().map(|(k, v)| (k.as_str(), v)).filter(|(k, v)| g.field(k) != **v).collect();
    if let Some(seen) = seen {
        let other: Map<String, Value> = changed.iter().filter(|(k, _)| seen[*k] != g.field(k)).map(|(k, _)| (k.to_string(), g.field(k))).collect();
        if !other.is_empty() {
            return Ok(json!({ "conflict": other }));
        }
    }
    let due_left = !fields.contains_key("due") || fields["due"] == g.field("due");
    for (k, v) in changed {
        if let Some(key) = wrong(k, v, book.now) {
            return Err(user(key));
        }
        let set = |column: &str, v: &dyn rusqlite::ToSql| act.c.execute(&format!("UPDATE goals SET {column} = ?2 WHERE id = ?1"), params![id, v]);
        match k {
            "name" => set("name", &clip(v.as_str().unwrap_or_default(), NAME_MAX))?,
            "memo" => set("memo", &clip(v.as_str().unwrap_or_default(), MEMO_MAX))?,
            "kind" => set("kind", &v.as_str())?,
            "target" => set("target", &v.as_i64())?,
            "due" => {
                if !v.is_null() {
                    set("monthly", &None::<i64>)?;
                }
                set("due", &v.as_str())?
            }
            // A month to finish by and an amount to put in every month do not go together: the month wins.
            "monthly" if due_left && g.calc.due.is_some() || fields.get("due").is_some_and(|d| !d.is_null()) => 0,
            "monthly" => {
                if g.calc.due.is_some() {
                    set("due", &None::<&str>)?;
                }
                set("monthly", &v.as_i64())?
            }
            "start" => {
                let lows = ledger::lows(act.c)?;
                act.c.execute("UPDATE moves SET amount = ?2 WHERE kind = 'start' AND dst_goal = ?1", params![id, v.as_i64().unwrap_or(0)])?;
                if ledger::sank(&lows, &ledger::lows(act.c)?) {
                    return Err(user("bad.start_low"));
                }
                1
            }
            _ => return Err(user("error.bad_goal")),
        };
    }
    Ok(json!({}))
}

pub fn pause(act: &Act, id: i64, on: bool) -> Rpc {
    let book = act.book()?;
    let g = book.live(id)?;
    if on && (g.calc.done() || g.calc.late()) {
        return Err(user("error.pause"));
    }
    act.c.execute("UPDATE goals SET paused = ?2 WHERE id = ?1", params![id, on.then(|| book.now.to_string())])?;
    Ok(json!({}))
}

pub fn shift(act: &Act, id: i64, by: i64) -> Rpc {
    let book = act.book()?;
    let g = book.live(id)?;
    if let Some(o) = book.neighbor(g, by) {
        for (a, b) in [(g, o), (o, g)] {
            act.c.execute("UPDATE goals SET pos = ?2 WHERE id = ?1", [a.id, b.pos])?;
        }
    }
    Ok(json!({}))
}

fn finish(act: &Act, id: i64, held: i64) -> Out<()> {
    let left = act.book()?.live(id)?.calc.held;
    if left > 0 {
        act.put("move", Place::Goal(id), Place::Pool, left, "")?;
    }
    act.c.execute("UPDATE goals SET ended_on = ?2, ended_held = ?3, paused = NULL WHERE id = ?1", params![id, day::write(act.app.today()), held])?;
    Ok(())
}

pub fn end(act: &Act, id: i64) -> Rpc {
    let held = act.book()?.live(id)?.calc.held;
    finish(act, id, held)?;
    Ok(json!({}))
}

pub fn reopen(act: &Act, id: i64) -> Rpc {
    let book = act.book()?;
    if book.get(id)?.active() {
        return Ok(json!({}));
    }
    if book.active().count() >= MOST {
        return Err(user("error.goals_full"));
    }
    act.c.execute("UPDATE goals SET ended_on = NULL, ended_held = NULL WHERE id = ?1", [id])?;
    Ok(json!({}))
}

/// Ended goals can be removed too. The records stay, with the name the goal had.
pub fn delete(act: &Act, ids: &[i64], keep: bool) -> Rpc {
    let book = act.book()?;
    for id in ids {
        let g = book.get(*id)?;
        if keep && g.calc.held > 0 {
            act.put("move", Place::Goal(*id), Place::Pool, g.calc.held, "")?;
        }
        for side in ["src", "dst"] {
            act.c.execute(&format!("UPDATE moves SET {side}_name = ?2 WHERE {side}_goal = ?1"), params![id, g.name])?;
        }
        act.c.execute("DELETE FROM goals WHERE id = ?1", [id])?;
    }
    Ok(json!({}))
}

fn amount(args: &Value) -> Out<i64> {
    args["amount"].as_i64().filter(|n| (1..=TOP).contains(n)).ok_or_else(|| user("error.amount"))
}

fn memo(args: &Value) -> String {
    clip(args["memo"].as_str().unwrap_or_default(), MEMO_MAX)
}

fn ends(book: &Book, args: &Value) -> Out<(Place, Place)> {
    let (Some(from), Some(to)) = (Place::read(&args["from"]), Place::read(&args["to"])) else { return Err(user("error.same_place")) };
    for p in [from, to] {
        if let Place::Goal(id) = p {
            book.live(id)?;
        }
    }
    if from == to { Err(user("error.same_place")) } else { Ok((from, to)) }
}

pub fn transfer(act: &Act, args: &Value) -> Rpc {
    let book = act.book()?;
    let n = amount(args)?;
    let (from, to) = ends(&book, args)?;
    book.can_give(from, n)?;
    book.can_take(to, n)?;
    act.put(if from == Place::Pool { "assign" } else { "move" }, from, to, n, &memo(args))?;
    Ok(json!({}))
}

pub fn transfer_preview(book: &Book, args: &Value) -> Rpc {
    let (from, to) = ends(book, args)?;
    let n = amount(args);
    let bad = n.clone().and_then(|n| book.can_give(from, n).and_then(|()| book.can_take(to, n))).err().map(|e| e.1);
    let n = n.unwrap_or(0);
    let side = |p: Place, by: i64| -> Rpc { match p {
        Place::Goal(id) => {
            let k = book.live(id)?.calc;
            let after = goals::Calc { held: (k.held + by).max(0), put: k.put + by, ..k };
            Ok(json!({ "held": [k.held, k.held + by], "need": [k.need(), after.need()], "more": [k.more(), after.more()] }))
        }
        _ => Ok(json!({ "held": [book.pool, book.pool + by], "need": null, "more": null })),
    } };
    Ok(json!({ "from": side(from, -n)?, "to": side(to, n)?, "bad": bad }))
}

/// A year after the month it was due, and never in the past.
fn next_due(book: &Book, due: Option<Month>) -> Month {
    due.map(|d| d.plus(12)).filter(|d| *d >= book.now).unwrap_or(book.now.plus(12))
}

pub fn spend_preview(book: &Book, args: &Value) -> Rpc {
    let g = book.live(args["id"].as_i64().unwrap_or(0))?;
    let n = amount(args);
    let bad = n.clone().and_then(|n| book.can_give(Place::Goal(g.id), n)).err().map(|e| e.1);
    let after = goals::Calc { held: (g.calc.held - n.unwrap_or(0)).max(0), ..g.calc };
    Ok(json!({ "held": after.held, "need": after.need(), "bad": bad, "again_due": next_due(book, g.calc.due).to_string() }))
}

pub fn spend(act: &Act, args: &Value) -> Rpc {
    let book = act.book()?;
    let g = book.live(args["id"].as_i64().unwrap_or(0))?;
    let n = amount(args)?;
    book.can_give(Place::Goal(g.id), n)?;
    act.put("spend", Place::Goal(g.id), Place::Out, n, &memo(args))?;
    match args["then"].as_str().unwrap_or("stay") {
        "end" => finish(act, g.id, g.calc.held)?,
        "again" => {
            let due = if args["due"].is_null() { json!(next_due(&book, g.calc.due).to_string()) } else { args["due"].clone() };
            if let Some(key) = wrong("due", &due, book.now) {
                return Err(user(key));
            }
            act.c.execute("UPDATE goals SET due = ?2, monthly = NULL, paused = NULL WHERE id = ?1", params![g.id, due.as_str()])?;
        }
        _ => {}
    }
    Ok(json!({}))
}

/// Money leaves the plan without a goal.
pub fn take_out(act: &Act, args: &Value) -> Rpc {
    let n = amount(args)?;
    act.book()?.can_give(Place::Pool, n)?;
    act.put("out", Place::Pool, Place::Out, n, &memo(args))?;
    Ok(json!({}))
}

pub fn set_capacity(act: &Act, amount: Option<i64>) -> Rpc {
    if amount.is_some_and(|n| !(0..=TOP).contains(&n)) {
        return Err(user("error.amount"));
    }
    db::put_setting(act.c, "capacity", &json!(amount))?;
    Ok(json!({}))
}

pub fn set_currency(act: &Act, currency: &str) -> Rpc {
    let book = act.book()?;
    if !CURRENCIES.contains(&currency) {
        return Err(user("error.failed"));
    }
    if book.money.cur == currency {
        return Ok(json!({}));
    }
    if !book.goals.is_empty() || ledger::any(act.c)? {
        return Err(user("error.currency_kept"));
    }
    db::put_setting(act.c, "currency", &json!(currency))?;
    // An amount kept in the unit of the old currency would mean something else now.
    db::put_setting(act.c, "capacity", &Value::Null)?;
    let draft = db::setting(act.c, "draft")?;
    db::put_setting(act.c, "draft", &json!({ "text": draft["text"], "preview": null }))?;
    Ok(json!({}))
}
