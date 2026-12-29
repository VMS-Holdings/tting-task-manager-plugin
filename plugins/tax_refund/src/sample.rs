//! The made-up data to look around with, and telling it from the person's own.
use crate::db::{self, Tape};
use crate::model::*;
use crate::rpc::{Out, Rpc, user};
use crate::store;
use crate::text::Texts;
use rusqlite::Connection;
use serde_json::{Map, Value, json};

/// Whether this is the sample text as it was put in, in any language.
pub fn is_text(texts: &Texts, text: &str) -> bool {
    let plain = |t: &str| t.replace('\r', "").trim().to_string();
    let text = plain(text);
    !text.is_empty() && crate::LANGS.iter().any(|lang| plain(&texts.t(lang, "sample.text", &[])) == text)
}

/// Nothing is saved at all.
pub fn empty(c: &Connection) -> Out<bool> {
    let records = db::count(c, "SELECT count(*) FROM records", [])?;
    Ok(records == 0 && store::load(c)?.me == Me::default() && store::note(c)?["text"] == "")
}

/// Made-up records, answers and the note, each of the last two as one.
pub fn count(c: &Connection) -> Out<i64> {
    let me = db::setting(c, "me")?["sample"].as_array().is_some_and(|l| !l.is_empty());
    let note = store::note(c)?["sample"] == true;
    Ok(db::count(c, "SELECT count(*) FROM records WHERE sample", [])? + i64::from(me) + i64::from(note))
}

fn rows(say: impl Fn(&str) -> String) -> Vec<(&'static str, Value)> {
    let job = Job {
        name: say("sample.job"),
        pay: 48_000_000,
        bonus: Some(3_000_000),
        held_kind: HeldKind::Total,
        pension: Some(2_280_000),
        health: Some(1_952_000),
        employment: Some(459_000),
        income_tax: Some(2_760_000),
        local_tax: Some(276_000),
        ..Job::default()
    };
    let spend = |category, title: &str, amount, to_month| ("spend", to(&Spend { category, title: say(title), amount, to: to_month, ..Spend::default() }));
    vec![
        ("job", to(&job)),
        spend(Cat::CardCredit, "sample.credit", 14_800_000, 11),
        spend(Cat::CardDebit, "sample.debit", 4_200_000, 10),
        spend(Cat::CardTransit, "sample.transit", 620_000, 11),
        spend(Cat::Insurance, "sample.insurance", 960_000, 12),
        spend(Cat::PensionSaving, "sample.pension", 1_200_000, 12),
    ]
}

pub fn load(c: &Connection, texts: &Texts, lang: &str) -> Rpc {
    if !empty(c)? {
        return Err(user("error.has_data"));
    }
    let mut tape = Tape::new(c);
    for (kind, body) in rows(|key| texts.t(lang, key, &[])) {
        tape.insert(kind, &body, true)?;
    }
    let v = |key: &str| Ok::<_, rusqlite::Error>(db::setting(c, key)?["v"].as_i64().unwrap_or(0) + 1);
    let me = Me { birth_year: Some(1992), no_home: Tri::Yes, householder: Tri::Yes, rent_home_ok: Tri::Yes, ..Me::default() };
    tape.set("me", json!({ "body": to(&me), "v": v("me")?, "sample": ["birth_year", "no_home", "householder", "rent_home_ok"] }))?;
    let note = texts.t(lang, "sample.note", &[]);
    tape.set("note", json!({ "text": note, "v": v("note")?, "from": note }))?;
    Ok(json!({ "undo": tape.finish()? }))
}

/// Takes out what is made up, also where the person changed it. Answers and a note they wrote themselves stay.
pub fn clear(c: &Connection, texts: &Texts) -> Out<i64> {
    let n = count(c)?;
    c.execute("DELETE FROM records WHERE sample", [])?;
    let me = db::setting(c, "me")?;
    if let Some(made_up) = me["sample"].as_array().filter(|l| !l.is_empty()) {
        let (mut body, zero) = (to(&of::<Me>(&me["body"])), to(&Me::default()));
        for k in made_up.iter().filter_map(Value::as_str) {
            body[k] = zero[k].clone();
        }
        db::put_setting(c, "me", &json!({ "body": body, "v": me["v"].as_i64().unwrap_or(0) + 1, "sample": [] }))?;
    }
    let note = store::note(c)?;
    if note["sample"] == true {
        db::put_setting(c, "note", &json!({ "text": "", "v": note["v"].as_i64().unwrap_or(0) + 1 }))?;
    }
    let dismissed: Vec<Value> = db::setting(c, "dismissed")?.as_array().into_iter().flatten().filter(|d| d["card"]["sample"] != true).cloned().collect();
    db::put_setting(c, "dismissed", &json!(dismissed))?;
    if db::setting(c, "draft")?["text"].as_str().is_some_and(|t| is_text(texts, t)) {
        db::put_setting(c, "draft", &Value::Null)?;
    }
    for key in ["finds", "tried", "offer"] {
        db::put_setting(c, key, &Value::Null)?;
    }
    // Taking an earlier change back would bring made-up records in again.
    c.execute("DELETE FROM undo", [])?;
    db::bump(c)?;
    Ok(n)
}

/// What the band over the screen offers.
pub fn band(c: &Connection) -> Out<Map<String, Value>> {
    let n = count(c)?;
    let (tried, offer) = (db::setting(c, "tried")? == true, db::setting(c, "offer")? == "due");
    Ok(Map::from_iter([("sample".into(), json!(n)), ("sample_try".into(), json!(n > 0 && !tried)), ("sample_offer".into(), json!(n > 0 && offer))]))
}
