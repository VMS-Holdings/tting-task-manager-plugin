//! The cards of found deductions: keeping them, answering one by a saving, putting one away.
use crate::db::{self, Tape};
use crate::rpc::{Out, Rpc, user};
use crate::store::{load, note};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Changes when anything a finding was made from changes. Papers do not count.
pub fn mark(c: &Connection) -> Out<String> {
    let mut d = load(c)?;
    d.me.docs.clear();
    d.jobs.iter_mut().for_each(|r| r.body.docs.clear());
    d.family.iter_mut().for_each(|r| r.body.docs.clear());
    d.spends.iter_mut().for_each(|r| r.body.docs.clear());
    let mut h = DefaultHasher::new();
    (note(c)?["text"].as_str().unwrap_or_default(), &d.me).hash(&mut h);
    d.jobs.iter().for_each(|r| (r.id, &r.body).hash(&mut h));
    d.sides.iter().for_each(|r| (r.id, &r.body).hash(&mut h));
    d.family.iter().for_each(|r| (r.id, &r.body).hash(&mut h));
    d.spends.iter().for_each(|r| (r.id, &r.body).hash(&mut h));
    Ok(format!("{:x}", h.finish()))
}

/// The found card that a saving answers.
pub struct Card {
    finds: Value,
    at: usize,
    fresh: bool,
}

impl Card {
    pub fn open(c: &Connection, key: &Value) -> Out<Option<Card>> {
        let finds = db::setting(c, "finds")?;
        let at = finds["cards"].as_array().into_iter().flatten().position(|x| key.is_string() && x["key"] == *key);
        let fresh = finds["mark"] == mark(c)?;
        Ok(at.map(|at| Card { finds, at, fresh }))
    }

    pub fn card(&self) -> &Value {
        &self.finds["cards"][self.at]
    }

    pub fn sample(&self) -> bool {
        self.card()["sample"] == true
    }

    /// Its own saving does not make the other cards old.
    pub fn done(mut self, tape: &mut Tape, rec: Option<i64>) -> Out<()> {
        self.finds["cards"][self.at]["done"] = json!(true);
        self.finds["cards"][self.at]["rec"] = json!(rec);
        if self.fresh {
            self.finds["mark"] = json!(mark(tape.c)?);
        }
        Ok(tape.set("finds", self.finds)?)
    }
}

/// Keeps what was found, in place of what was found before.
pub fn keep_finds(c: &Connection, found: &Value, mark: &str) -> Rpc {
    let (run, note, d) = (db::rev(c)?, note(c)?, load(c)?);
    let made_up = |e: &Value| match e["kind"].as_str() {
        Some("note") => note["sample"] == true,
        _ => d.spends.iter().any(|x| x.sample && (e["id"] == x.id || (e["id"].is_null() && e["text"] == x.body.title.as_str()))),
    };
    let cards = found["cards"].as_array().into_iter().flatten().cloned().enumerate().map(|(n, mut card)| {
        // A panel left open from an earlier run must not answer a card of this one.
        card["key"] = json!(format!("f{run}-{}", n + 1));
        card["sample"] = json!(card["evidence"].as_array().is_some_and(|l| !l.is_empty() && l.iter().all(made_up)));
        card
    });
    db::put_setting(c, "finds", &json!({ "by": found["by"], "run": run, "mark": mark, "cards": cards.collect::<Vec<_>>() }))?;
    db::bump(c)?;
    Ok(Value::Null)
}

pub fn dismiss(c: &Connection, key: &str) -> Rpc {
    let mut finds = db::setting(c, "finds")?;
    let mut dismissed = db::setting(c, "dismissed")?.as_array().cloned().unwrap_or_default();
    let run = finds["run"].clone();
    let cards = finds["cards"].as_array_mut().ok_or_else(|| user("error.gone"))?;
    let at = cards.iter().position(|x| x["key"] == key).ok_or_else(|| user("error.gone"))?;
    let card = cards.remove(at);
    dismissed.push(json!({ "claim": card["claim"], "text": card["evidence"][0]["text"], "run": run, "at": at, "card": card }));
    db::put_setting(c, "finds", &finds)?;
    db::put_setting(c, "dismissed", &json!(dismissed))?;
    db::bump(c)?;
    Ok(Value::Null)
}

/// The card comes back too while its finding is still the last one.
pub fn restore(c: &Connection, n: Option<usize>) -> Rpc {
    let mut dismissed = db::setting(c, "dismissed")?.as_array().cloned().unwrap_or_default();
    let n = n.filter(|n| *n < dismissed.len()).ok_or_else(|| user("error.gone"))?;
    let back = dismissed.remove(n);
    let mut finds = db::setting(c, "finds")?;
    if finds["run"] == back["run"]
        && let Some(cards) = finds["cards"].as_array_mut()
    {
        cards.insert(cards.len().min(back["at"].as_u64().unwrap_or(0) as usize), back["card"].clone());
        db::put_setting(c, "finds", &finds)?;
    }
    db::put_setting(c, "dismissed", &json!(dismissed))?;
    db::bump(c)?;
    Ok(Value::Null)
}
