//! Cards from a text: the one list of proposals, how it is made, corrected and put in a deck.
use crate::app::{App, Now};
use crate::rpc::{Out, Rpc, user};
use crate::rules::{self, front_key, squash};
use crate::store::{self, New};
use crate::{ai, db, sample};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub const TEXT_MAX: usize = 12_000;
const PART: usize = 6_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub id: i64,
    pub front: String,
    pub back: String,
    pub example: String,
    pub quote: String,
    pub back_ai: bool,
    pub example_ai: bool,
    pub chosen: bool,
    pub duplicate: bool,
    pub before: bool,
    edited: bool,
}

impl Proposal {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Proposal {
            id: r.get(0)?,
            front: r.get(1)?,
            back: r.get(2)?,
            example: r.get(3)?,
            quote: r.get(4)?,
            back_ai: r.get(5)?,
            example_ai: r.get(6)?,
            chosen: r.get(7)?,
            duplicate: r.get(8)?,
            before: r.get(9)?,
            edited: r.get(10)?,
        })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "front": self.front, "back": self.back, "example": self.example, "quote": self.quote, "back_ai": self.back_ai,
            "example_ai": self.example_ai, "chosen": self.chosen, "duplicate": self.duplicate })
    }
}

pub fn rows(c: &Connection) -> Out<Vec<Proposal>> {
    Ok(db::all(c, "SELECT id, front, back, example, quote, back_ai, example_ai, chosen, duplicate, before, edited FROM proposals ORDER BY id", [], Proposal::of)?)
}

fn row(c: &Connection, id: i64) -> Out<Proposal> {
    rows(c)?.into_iter().find(|r| r.id == id).ok_or_else(|| user("error.no_card"))
}

/// How the list is being made: `state`, `by`, `done`, `total`, `name`, `dropped`, `skipped`, `cut`, `kind`, `sample`, and `id` of the run.
pub fn job(c: &Connection) -> Out<Value> {
    Ok(db::setting(c, "job")?)
}

pub fn reading(job: &Value) -> bool {
    job["state"] == "reading"
}

fn draft(c: &Connection) -> Out<Value> {
    let d = db::setting(c, "draft")?;
    Ok(json!({ "text": d["text"].as_str().unwrap_or_default(), "kind": store::read_kind(d["kind"].as_str().unwrap_or_default()), "level": read_level(d["level"].as_str().unwrap_or_default()) }))
}

pub fn read_level(v: &str) -> &'static str {
    match v {
        "easy" => "easy",
        "hard" => "hard",
        _ => "auto",
    }
}

fn too_long(text: &str) -> bool {
    text.chars().count() > TEXT_MAX
}

/// What is in the box and what was picked last.
pub fn set_draft(c: &Connection, text: &str, kind: &str, level: &str) -> Out<()> {
    if too_long(text) {
        return Err(user("error.too_long"));
    }
    Ok(db::put_setting(c, "draft", &json!({ "text": text, "kind": store::read_kind(kind), "level": read_level(level) }))?)
}

/// The deck the cards go to; none is a new one.
fn target(c: &Connection) -> Out<(Option<i64>, Option<String>)> {
    let t = db::setting(c, "target")?;
    let deck = t["deck"].as_i64().filter(|d| store::kind_of(c, *d).is_ok());
    Ok((deck, t["name"].as_str().map(String::from)))
}

/// Marks the cards the deck, or an earlier line, has already. Only a mark that changes changes what is chosen.
pub fn recheck(c: &Connection) -> Out<()> {
    let all = rows(c)?;
    if all.is_empty() {
        return Ok(());
    }
    let deck = target(c)?.0;
    let mut seen = HashSet::new();
    for r in all {
        let key = front_key(&r.front);
        let there = deck.map(|d| store::is_there(c, d, &key)).transpose()?.unwrap_or(false);
        let duplicate = !key.is_empty() && (there || !seen.insert(key));
        if duplicate != r.duplicate {
            let sql = if duplicate { "duplicate = 1, before = chosen, chosen = 0" } else { "duplicate = 0, chosen = chosen OR before" };
            c.execute(&format!("UPDATE proposals SET {sql} WHERE id = ?1"), [r.id])?;
        }
    }
    Ok(())
}

pub fn json(c: &Connection, app: &App) -> Rpc {
    let (d, j, (deck, name)) = (draft(c)?, job(c)?, target(c)?);
    let all = rows(c)?;
    let default = match j["name"].as_str().filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => app.say("make.default_name"),
    };
    let or = |k: &str, other: Value| if j[k].is_null() { other } else { j[k].clone() };
    Ok(json!({
        "text": d["text"], "kind": d["kind"], "level": d["level"], "state": or("state", json!("idle")), "by": j["by"], "done": or("done", json!(0)), "total": or("total", json!(0)),
        "dropped": or("dropped", json!(0)), "skipped": or("skipped", json!([])), "cut": j["cut"] == true,
        "target": { "deck": deck, "name": match name { Some(n) => n, None => store::free_name(c, &default)? } },
        "chosen": all.iter().filter(|r| r.chosen).count(), "rows": all.iter().map(Proposal::json).collect::<Vec<_>>(),
    }))
}

pub fn set_target(c: &Connection, deck: Option<i64>, name: Option<&str>) -> Out<()> {
    if let Some(d) = deck {
        store::kind_of(c, d)?;
    }
    db::put_setting(c, "target", &json!({ "deck": deck, "name": name.map(squash) }))?;
    recheck(c)?;
    Ok(db::bump(c)?)
}

/// Clears the way for a new list. Some(n): n cards wait and the person has not said to drop them.
fn clear_way(c: &Connection, text: &str, replace: bool) -> Out<Option<usize>> {
    if text.trim().is_empty() {
        return Err(user("error.empty_text"));
    }
    if too_long(text) {
        return Err(user("error.too_long"));
    }
    if reading(&job(c)?) {
        return Err(user("error.busy"));
    }
    let waiting = rows(c)?.len();
    if waiting > 0 && !replace {
        return Ok(Some(waiting));
    }
    c.execute("DELETE FROM proposals", [])?;
    db::put_setting(c, "made_from", &json!(text))?;
    // A name typed for the list before does not fit this one.
    db::put_setting(c, "target", &json!({ "deck": target(c)?.0 }))?;
    Ok(None)
}

fn insert(c: &Connection, r: &ai::Found) -> Out<()> {
    c.execute(
        "INSERT INTO proposals (front, back, example, quote, front_key, back_ai, example_ai) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![r.front, r.back, r.example, r.quote, front_key(&r.front), r.back_ai, r.example_ai],
    )?;
    Ok(())
}

pub fn split(c: &Connection, text: &str, kind: &str, level: &str, replace: bool) -> Rpc {
    if let Some(n) = clear_way(c, text, replace)? {
        return Ok(json!({ "waiting": n }));
    }
    set_draft(c, text, kind, level)?;
    let out = rules::split(text);
    for (front, back, example) in &out.rows {
        insert(c, &ai::Found { front: front.clone(), back: back.clone(), example: example.clone(), quote: front.clone(), back_ai: false, example_ai: false })?;
    }
    db::put_setting(c, "job", &json!({ "state": "done", "by": "split", "done": 1, "total": 1, "kind": store::read_kind(kind), "skipped": out.skipped, "cut": out.cut, "sample": sample::is_text(c, text)? }))?;
    recheck(c)?;
    db::bump(c)?;
    Ok(json!({ "n": out.rows.len(), "skipped": out.skipped, "cut": out.cut }))
}

/// Starts reading the text in the background.
pub fn start(app: &Arc<App>, text: &str, kind: &str, level: &str, replace: bool) -> Rpc {
    let parts = rules::parts(text, PART, ai::CARDS);
    let (kind, level, id) = (store::read_kind(kind), read_level(level), db::batch());
    let waiting = app.write(|c| {
        if let Some(n) = clear_way(c, text, replace)? {
            return Ok(json!(n));
        }
        set_draft(c, text, kind, level)?;
        let job = json!({ "id": id, "state": "reading", "by": "ai", "done": 0, "total": parts.len(), "kind": kind, "dropped": 0, "sample": sample::is_text(c, text)? });
        db::put_setting(c, "job", &job)?;
        app.set_run(&id);
        db::bump(c)?;
        Ok(Value::Null)
    })?;
    if !waiting.is_null() {
        return Ok(json!({ "waiting": waiting }));
    }
    let (app, text) = (app.clone(), text.to_string());
    std::thread::spawn(move || {
        if let Err(e) = run(&app, &id, &parts, &text, kind, level) {
            eprintln!("making cards: {}", e.1);
            let _ = app.write(|c| finish(c, &id, "failed"));
        }
    });
    Ok(json!({ "started": true }))
}

/// The run is over, unless another one or `stop` was first.
fn finish(c: &Connection, id: &str, state: &str) -> Rpc {
    let mut j = job(c)?;
    if j["id"] == id && reading(&j) {
        j["state"] = json!(state);
        db::put_setting(c, "job", &j)?;
        db::bump(c)?;
    }
    Ok(Value::Null)
}

fn run(app: &Arc<App>, id: &str, parts: &[String], text: &str, kind: &str, level: &str) -> Out<()> {
    let (model, lang) = (app.model(), app.env().lang);
    let ask = ai::Ask { model: &model, lang: &lang, kind };
    let mine = |c: &Connection| -> Out<bool> {
        let j = job(c)?;
        Ok(j["id"] == id && reading(&j))
    };
    for (n, part) in parts.iter().enumerate() {
        let mut got = None;
        for _ in 0..2 {
            let c = app.db()?;
            if !mine(&c)? {
                return Ok(());
            }
            let have: Vec<String> = rows(&c)?.into_iter().map(|r| r.front).collect();
            drop(c);
            match ai::extract(&app.host, &ask, part, text, level, &have) {
                Ok(found) => {
                    got = Some(found);
                    break;
                }
                Err(e) => eprintln!("model: {e}"),
            }
        }
        let Some(found) = got else {
            app.write(|c| finish(c, id, "failed"))?;
            return Ok(());
        };
        app.write(|c| {
            if !mine(c)? {
                return Ok(Value::Null);
            }
            let mut j = job(c)?;
            let mut seen: HashSet<String> = rows(c)?.iter().map(|r| front_key(&r.front)).collect();
            for f in found.cards.iter().filter(|f| seen.insert(front_key(&f.front))) {
                insert(c, f)?;
            }
            if j["name"].is_null() && !found.name.is_empty() {
                j["name"] = json!(found.name);
            }
            j["dropped"] = json!(j["dropped"].as_i64().unwrap_or(0) + found.dropped);
            j["done"] = json!(n + 1);
            j["state"] = json!(if n + 1 == parts.len() { "done" } else { "reading" });
            db::put_setting(c, "job", &j)?;
            recheck(c)?;
            db::bump(c)?;
            Ok(Value::Null)
        })?;
    }
    Ok(())
}

pub fn stop(c: &Connection) -> Out<bool> {
    let mut j = job(c)?;
    let was = reading(&j);
    if was {
        j["state"] = json!("stopped");
        db::put_setting(c, "job", &j)?;
        db::bump(c)?;
    }
    Ok(was)
}

/// What a line may hold while it is being corrected. Empty boxes are caught when the cards are saved.
pub fn update(c: &Connection, id: i64, v: &Value) -> Out<Proposal> {
    let was = row(c, id)?;
    let get = |k: &str, old: &str| v[k].as_str().map_or_else(|| old.to_string(), |s| s.trim().replace("\r\n", "\n"));
    let (front, back, example) = (squash(&get("front", &was.front)), get("back", &was.back), get("example", &was.example));
    let full = |s: &str| if s.is_empty() { "-".to_string() } else { s.to_string() };
    store::check(&[full(&front), full(&back), example.clone()])?;
    let edited = was.edited || (&front, &back, &example) != (&was.front, &was.back, &was.example);
    let chosen = v["chosen"].as_bool();
    c.execute(
        "UPDATE proposals SET front = ?2, back = ?3, example = ?4, front_key = ?5, back_ai = ?6, example_ai = ?7, chosen = ?8, before = ?9, edited = ?10 WHERE id = ?1",
        params![
            id,
            front,
            back,
            example,
            front_key(&front),
            was.back_ai && back == was.back,
            was.example_ai && example == was.example,
            chosen.unwrap_or(was.chosen),
            chosen.unwrap_or(was.before),
            edited
        ],
    )?;
    recheck(c)?;
    db::bump(c)?;
    row(c, id)
}

pub fn choose(c: &Connection, on: bool) -> Out<()> {
    c.execute("UPDATE proposals SET chosen = ?1 AND NOT duplicate, before = ?1", [on])?;
    Ok(db::bump(c)?)
}

/// Drops the list. The text stays in the box.
pub fn discard(c: &Connection) -> Out<usize> {
    let n = c.execute("DELETE FROM proposals", [])?;
    db::put_setting(c, "job", &Value::Null)?;
    db::put_setting(c, "target", &Value::Null)?;
    db::put_setting(c, "made_from", &Value::Null)?;
    db::bump(c)?;
    Ok(n)
}

/// Puts cards in the deck: those with the ids in `take`, else the chosen ones. `keep`: the others stay for another time.
pub fn save(c: &Connection, now: &Now, app: &App, take: Option<&[i64]>, keep: bool) -> Rpc {
    let j = job(c)?;
    if reading(&j) {
        return Err(user("error.busy"));
    }
    let chosen: Vec<Proposal> = rows(c)?.into_iter().filter(|r| take.map_or(r.chosen, |ids| ids.contains(&r.id))).collect();
    if chosen.is_empty() {
        return Err(user("error.none_chosen"));
    }
    let wrong: Vec<Value> = chosen
        .iter()
        .filter_map(|r| store::check(&[r.front.clone(), r.back.clone(), r.example.clone()]).err().map(|e| json!({ "id": r.id, "bad": e.1 })))
        .collect();
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    let made_up = j["sample"] == true;
    let deck = match target(c)?.0 {
        Some(d) => d,
        None => {
            let name = json(c, app)?["target"]["name"].as_str().unwrap_or_default().to_string();
            store::add_deck(c, now, &name, j["kind"].as_str().unwrap_or_default(), made_up)?
        }
    };
    store::room(c, deck, chosen.len())?;
    for r in &chosen {
        let card = [r.front.clone(), r.back.clone(), r.example.clone()];
        store::insert(c, now, deck, &New { card, back_ai: r.back_ai, example_ai: r.example_ai, sample: made_up && !r.edited })?;
        c.execute("DELETE FROM proposals WHERE id = ?1", [r.id])?;
    }
    if !keep || rows(c)?.is_empty() {
        let from = db::setting(c, "made_from")?;
        discard(c)?;
        let d = draft(c)?;
        // The next text may be in the box already.
        let text = d["text"].as_str().unwrap_or_default();
        let used = from.as_str().is_none_or(|t| squash(t) == squash(text));
        set_draft(c, if used { "" } else { text }, d["kind"].as_str().unwrap_or_default(), d["level"].as_str().unwrap_or_default())?;
    } else {
        recheck(c)?;
    }
    db::bump(c)?;
    Ok(json!({ "n": chosen.len(), "deck": deck, "name": store::deck_name(c, deck)?.0, "text": draft(c)?["text"] }))
}
