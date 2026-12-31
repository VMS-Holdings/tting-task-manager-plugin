//! What is saved: reading it and changing it. The screen, the previews and the tools all save through here.
use crate::cards::Card;
use crate::db::{self, Line, Tape};
pub use crate::form::check;
use crate::form::{DOCS, look_over};
use crate::model::*;
use crate::rpc::{Out, Rpc, s, user};
use crate::{day, simulate};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const NOTE_MAX: usize = 2000;

fn recs<T: serde::de::DeserializeOwned + Default>(lines: &[Line], kind: &str) -> Vec<Rec<T>> {
    lines.iter().filter(|l| l.kind == kind).map(|l| Rec { id: l.id, v: l.v, sample: l.sample, body: of(&l.body) }).collect()
}

pub fn load(c: &Connection) -> Out<Data> {
    let lines = db::lines(c)?;
    let me = of(&db::setting(c, "me")?["body"]);
    Ok(Data { me, jobs: recs(&lines, "job"), sides: recs(&lines, "side"), family: recs(&lines, "family"), spends: recs(&lines, "spend") })
}

pub fn todos(c: &Connection) -> Out<Vec<Rec<Todo>>> {
    Ok(recs(&db::lines(c)?, "todo"))
}

/// The body with every field of its kind, also those a later version added.
pub fn shape(kind: &str, body: &Value) -> Option<Value> {
    Some(match kind {
        "job" => to(&of::<Job>(body)),
        "side" => to(&of::<Side>(body)),
        "family" => to(&of::<Person>(body)),
        "spend" => to(&of::<Spend>(body)),
        "todo" => to(&of::<Todo>(body)),
        "me" => to(&of::<Me>(body)),
        _ => return None,
    })
}

/// A saved row as the screen gets it.
pub fn rec(line: &Line) -> Value {
    let mut out = shape(&line.kind, &line.body).unwrap_or_else(|| json!({}));
    (out["id"], out["v"], out["sample"]) = (json!(line.id), json!(line.v), json!(line.sample));
    out
}

/// My answers with their `v`.
pub fn me(c: &Connection) -> Rpc {
    let kept = db::setting(c, "me")?;
    let mut out = to(&of::<Me>(&kept["body"]));
    out["v"] = json!(kept["v"].as_i64().unwrap_or(0));
    Ok(out)
}

/// `{ text, v, sample }` of what happened this year.
pub fn note(c: &Connection) -> Rpc {
    let kept = db::setting(c, "note")?;
    let text = kept["text"].as_str().unwrap_or_default();
    Ok(json!({ "text": text, "v": kept["v"].as_i64().unwrap_or(0), "sample": !text.is_empty() && kept["from"] == text }))
}

pub fn find<T>(list: &[Rec<T>], id: i64) -> Option<&Rec<T>> {
    list.iter().find(|r| r.id == id)
}

/// The saved body of one record. `me` has no id.
pub fn body_of(d: &Data, kind: &str, id: i64) -> Option<Value> {
    match kind {
        "job" => find(&d.jobs, id).map(|r| to(&r.body)),
        "side" => find(&d.sides, id).map(|r| to(&r.body)),
        "family" => find(&d.family, id).map(|r| to(&r.body)),
        "spend" => find(&d.spends, id).map(|r| to(&r.body)),
        "me" => Some(to(&d.me)),
        _ => None,
    }
}

/// The same with `id`, `v` and `sample`.
pub fn rec_of(d: &Data, kind: &str, id: i64) -> Option<Value> {
    match kind {
        "job" => find(&d.jobs, id).map(Rec::json),
        "side" => find(&d.sides, id).map(Rec::json),
        "family" => find(&d.family, id).map(Rec::json),
        "spend" => find(&d.spends, id).map(Rec::json),
        _ => None,
    }
}

/// The data as if this body were saved.
pub fn apply(d: &mut Data, kind: &str, id: i64, body: &Value) {
    fn put<T: serde::de::DeserializeOwned + Default>(list: &mut Vec<Rec<T>>, id: i64, body: &Value) {
        match list.iter_mut().find(|r| r.id == id) {
            Some(r) => r.body = of(body),
            None => list.push(Rec { id, v: 0, sample: false, body: of(body) }),
        }
    }
    match kind {
        "job" => put(&mut d.jobs, id, body),
        "side" => put(&mut d.sides, id, body),
        "family" => put(&mut d.family, id, body),
        "spend" => put(&mut d.spends, id, body),
        "me" => d.me = of(body),
        _ => {}
    }
}

fn saved(id: impl Into<Value>, v: i64, tape: Tape) -> Rpc {
    Ok(json!({ "id": id.into(), "v": v, "undo": tape.finish()? }))
}

fn late(args: &Value, v: i64) -> bool {
    args["v"].as_i64().is_some_and(|given| given != v)
}

/// `record.save`: a new record, or the given fields of one.
pub fn save(c: &Connection, args: &Value) -> Rpc {
    let line = match args["id"].as_i64() {
        Some(id) => Some(db::line(c, id)?),
        None => None,
    };
    if line == Some(None) {
        return Ok(json!({ "gone": true }));
    }
    let line = line.flatten();
    if let Some(l) = line.as_ref().filter(|l| late(args, l.v)) {
        return Ok(json!({ "conflict": rec(l) }));
    }
    let kind = line.as_ref().map_or_else(|| s(args, "kind"), |l| l.kind.clone());
    let d = load(c)?;
    let card = Card::open(c, &args["find"])?;
    let mut tape = Tape::new(c);
    // Pressed again, here or in another window: what the card asked for is there already.
    let already = card.as_ref().filter(|k| line.is_none() && k.card()["done"] == true).and_then(|k| k.card()["rec"].as_i64());
    if let Some(there) = already.map(|id| db::line(c, id)).transpose()?.flatten() {
        return saved(there.id, there.v, tape);
    }
    let was = line.as_ref().and_then(|l| shape(&l.kind, &l.body));
    let (body, mut bad) = look_over(&kind, &d, was.clone(), line.as_ref().map(|l| l.id), &args["body"]);
    if kind == "todo" && line.is_none() && todos(c)?.len() >= TODOS {
        bad.insert("text".into(), json!("bad.todos_full"));
    }
    if !bad.is_empty() {
        return Ok(json!({ "wrong": bad }));
    }
    let (id, v) = match &line {
        Some(l) if was.as_ref() == Some(&body) => (l.id, l.v),
        Some(l) => (l.id, tape.update(l, &body)?),
        None => (tape.insert(&kind, &body, card.as_ref().is_some_and(Card::sample))?, 1),
    };
    if let Some(card) = card {
        card.done(&mut tape, Some(id))?;
    }
    saved(id, v, tape)
}

/// `me.save`. An answer the sample gave is the person's own once they change it.
pub fn save_me(c: &Connection, args: &Value) -> Rpc {
    let kept = db::setting(c, "me")?;
    let v = kept["v"].as_i64().unwrap_or(0);
    if late(args, v) {
        return Ok(json!({ "conflict": me(c)? }));
    }
    let d = load(c)?;
    let body = match check("me", &d, None, &args["body"]) {
        Ok(body) => body,
        Err(bad) => return Ok(json!({ "wrong": bad })),
    };
    let card = Card::open(c, &args["find"])?;
    let was = to(&d.me);
    let changed: Vec<&String> = body.as_object().into_iter().flatten().map(|(k, _)| k).filter(|k| body[k.as_str()] != was[k.as_str()]).collect();
    let mut tape = Tape::new(c);
    let v = if changed.is_empty() { v } else { v + 1 };
    if !changed.is_empty() {
        let mut made_up: Vec<&str> = kept["sample"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|k| !changed.iter().any(|x| x == k)).collect();
        if card.as_ref().is_some_and(Card::sample) {
            made_up.extend(changed.iter().map(|k| k.as_str()));
        }
        tape.set("me", json!({ "body": body, "v": v, "sample": made_up }))?;
    }
    if let Some(card) = card {
        card.done(&mut tape, None)?;
    }
    saved("me", v, tape)
}

pub fn save_note(c: &Connection, args: &Value) -> Rpc {
    let text = args["text"].as_str().unwrap_or_default();
    if text.chars().count() > NOTE_MAX {
        return Err(user("error.note_long"));
    }
    let was = note(c)?;
    let v = was["v"].as_i64().unwrap_or(0);
    if late(args, v) {
        return Ok(json!({ "conflict": was }));
    }
    let mut tape = Tape::new(c);
    if was["text"] == text {
        return saved("note", v, tape);
    }
    tape.set("note", json!({ "text": text, "v": v + 1, "from": db::setting(c, "note")?["from"] }))?;
    saved("note", v + 1, tape)
}

pub fn hide(c: &Connection, on: bool) -> Rpc {
    db::put_setting(c, "hide", &json!(on))?;
    db::bump(c)?;
    Ok(Value::Null)
}

/// Those that are gone already are passed over.
pub fn delete(c: &Connection, ids: &[i64]) -> Rpc {
    let mut tape = Tape::new(c);
    let mut n = 0;
    for id in ids {
        if let Some(line) = db::line(c, *id)? {
            tape.remove(&line)?;
            n += 1;
        }
    }
    if n == 0 { Err(user("error.gone")) } else { Ok(json!({ "n": n, "undo": tape.finish()? })) }
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

pub fn set_doc(c: &Connection, args: &Value) -> Rpc {
    let doc = s(args, "doc");
    let toggled = |docs: &Value| {
        let rest = docs.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|k| *k != doc);
        json!(rest.chain((args["on"] == true).then_some(doc.as_str())).collect::<Vec<_>>())
    };
    if !DOCS.contains(&doc.as_str()) {
        return Err(user("error.failed"));
    }
    let out = if args["rec"] == "me" {
        save_me(c, &json!({ "body": { "docs": toggled(&me(c)?["docs"]) } }))?
    } else {
        let line = args["rec"].as_i64().map(|id| db::line(c, id)).transpose()?.flatten().ok_or_else(|| user("error.gone"))?;
        save(c, &json!({ "id": line.id, "body": { "docs": toggled(&rec(&line)["docs"]) } }))?
    };
    if out["wrong"].is_object() { Err(user("error.failed")) } else { Ok(Value::Null) }
}

/// Takes one change back, unless what came after it no longer fits: a second spouse, two kinds of tax cut.
pub fn undo(c: &Connection, token: &str) -> Rpc {
    let draft = db::take_back(c, token)?.ok_or_else(|| user("error.undo_late"))?;
    let d = load(c)?;
    let spouses = d.family.iter().filter(|p| p.body.relation == Relation::Spouse).count();
    let has = |kind| d.jobs.iter().any(|j| j.body.sme == kind);
    if spouses > 1 || (has(Sme::Youth) && has(Sme::Other)) {
        return Err(user("error.undo_late"));
    }
    Ok(json!({ "draft": draft }))
}

pub const TODOS: usize = 50;

/// One thing to do for each amount tried. `put` writes its text. An open one of the same category gets the new amount.
pub fn keep_todos(c: &Connection, add: &Value, put: impl Fn(Cat, i64) -> String) -> Rpc {
    let lines = db::lines(c)?;
    let mut tape = Tape::new(c);
    let (mut n, mut there) = (0, lines.iter().filter(|l| l.kind == "todo").count());
    for (cat, amount) in simulate::wanted(add).into_iter().filter_map(|(_, cat, amount)| Some((cat?, amount))) {
        let text: String = put(cat, amount).chars().take(80).collect();
        let open = lines.iter().find(|l| l.kind == "todo" && l.body["category"] == cat.key() && l.body["done"] != true);
        match open {
            Some(line) => {
                let mut body = line.body.clone();
                (body["text"], body["amount"]) = (json!(text), json!(amount));
                if body != line.body {
                    tape.update(line, &body)?;
                }
            }
            None if there >= TODOS => return Err(user("bad.todos_full")),
            None => {
                there += 1;
                tape.insert("todo", &to(&Todo { text, due: Some(format!("{}-12-31", day::YEAR)), category: Some(cat), amount: Some(amount), done: false, spend: None }), false)?;
            }
        }
        n += 1;
    }
    Ok(json!({ "n": n, "undo": tape.finish()? }))
}

/// Ticks a thing to do. With `record` the money is written down as spent in December, once.
pub fn finish_todo(c: &Connection, id: i64, on: bool, record: bool) -> Rpc {
    let line = db::line(c, id)?.filter(|l| l.kind == "todo").ok_or_else(|| user("error.gone"))?;
    let mut todo: Todo = of(&line.body);
    let mut tape = Tape::new(c);
    let there = todo.spend.map(|id| db::line(c, id)).transpose()?.flatten().map(|l| l.id);
    todo.spend = there;
    if let (true, None, Some(cat), Some(amount)) = (on && record, there, todo.category, todo.amount) {
        let body = json!({ "category": cat.key(), "amount": amount, "from": 12, "to": 12, "person": ME });
        let body = check("spend", &load(c)?, None, &body).map_err(|bad| user(bad.values().next().and_then(Value::as_str).unwrap_or("error.failed")))?;
        todo.spend = Some(tape.insert("spend", &body, line.sample)?);
    }
    todo.done = on;
    if to(&todo) != line.body {
        tape.update(&line, &to(&todo))?;
    }
    Ok(json!({ "undo": tape.finish()?, "spend": todo.spend }))
}
