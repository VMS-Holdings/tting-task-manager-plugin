//! Asking a person for what is missing. The plugin writes the text and keeps the answer, and sends nothing.
use crate::book::{Book, Card, Request, Why};
use crate::edit::{self, Skipped};
use crate::undo::Keep;
use crate::{ask, cards, dates, money};
use plugin_kit::db::{bump, one};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, now_ms};

const TEXT: usize = 5000;
/// Days a person gets to answer.
const DUE: i64 = 7;

pub fn list(book: &Book, args: &Value) -> Value {
    let state = s(args, "state");
    let n = |state: &str| book.requests.iter().filter(|r| r.state == state).count();
    let mut found: Vec<&Request> = book
        .requests
        .iter()
        .filter(|r| state.is_empty() || r.state == state)
        .collect();
    if state == "solved" {
        found.sort_by_key(|r| std::cmp::Reverse(r.solved_at));
    }
    json!({ "counts": { "asked": n("asked"), "answered": n("answered"), "solved": n("solved") }, "requests": found.into_iter().map(|r| cards::request(book, r)).collect::<Vec<_>>() })
}

fn due(v: &Value) -> Out<String> {
    let given = v.as_str().map(str::trim).filter(|t| !t.is_empty());
    let today = dates::today();
    match given {
        None => Ok(dates::iso(dates::plus(today, DUE))),
        Some(t) => dates::day(t)
            .filter(|d| *d >= today)
            .map(dates::iso)
            .ok_or_else(|| user("bad.due")),
    }
}

fn long(args: &Value, key: &str, most: usize, bad: &str) -> Out<String> {
    let text = s(args, key);
    if text.chars().count() > most {
        Err(user(bad))
    } else {
        Ok(text)
    }
}

/// The reasons a person can be asked about now.
fn current(card: &Card) -> impl Iterator<Item = &Why> {
    card.whys.iter().filter(|w| !w.is_progress())
}

fn custom(text: &str) -> Value {
    json!({ "code": "custom", "vars": { "text": text } })
}

pub fn add(c: &Connection, args: &Value) -> Rpc {
    let ids = edit::ids(args, "cards")?;
    let (due, who, who_ref) = (
        due(&args["due"])?,
        long(args, "who", 100, "bad.name")?,
        long(args, "who_ref", 100, "bad.name")?,
    );
    let (text, own) = (
        long(args, "text", TEXT, "bad.text")?,
        long(args, "custom", 500, "bad.text")?,
    );
    let book = Book::read(c)?;
    let (mut keep, mut skipped, mut n) = (Keep::default(), Skipped::default(), 0);
    for id in ids {
        let Some(card) = book.card(id) else {
            skipped.add(id, "gone");
            continue;
        };
        if card.state == "done" {
            skipped.add(id, "settled");
            continue;
        }
        let codes = args["codes"][id.to_string()].as_array();
        // Only what is really missing: the codes say which of it.
        let mut reasons: Vec<Value> = current(card)
            .filter(|w| codes.is_none_or(|codes| codes.iter().any(|k| w.is(k))))
            .map(|w| json!({ "code": w.code, "vars": w.vars }))
            .collect();
        if !own.is_empty() {
            reasons.push(custom(&own));
        }
        let open = card.request.and_then(|r| book.request(r));
        // An open request takes more reasons, and there is no second one for the same card use.
        if let Some(open) = open {
            let more: Vec<Value> = reasons
                .into_iter()
                .filter(|r| !open.reasons.contains(r))
                .collect();
            if more.is_empty() {
                skipped.add(id, "open");
                continue;
            }
            let all: Vec<&Value> = open.reasons.iter().chain(&more).collect();
            edit::touch(c, &mut keep, "requests", open.id)?;
            let mut set = Map::from_iter([("reasons".to_string(), json!(json!(all).to_string()))]);
            // The reference belongs to the person, so the two change together.
            for (key, by, v) in [
                ("who", "who", &who),
                ("who_ref", "who", &who_ref),
                ("due", "due", &due),
                ("text", "text", &text),
            ] {
                if args[by].as_str().is_some_and(|t| !t.trim().is_empty()) {
                    set.insert(key.into(), json!(v));
                }
            }
            // Only a new message asks again: without one the answer that came still stands.
            if set.contains_key("text") {
                set.insert("state".into(), json!("asked"));
            }
            edit::update(c, "requests", open.id, &set)?;
        } else if reasons.is_empty() {
            skipped.add(id, "changed");
            continue;
        } else {
            let set = json!({ "sample": card.sample, "card": id, "reasons": json!(reasons).to_string(), "who": who, "who_ref": who_ref, "due": due, "text": text, "at": now_ms() });
            keep.made(
                "requests",
                edit::insert(c, "requests", set.as_object().unwrap_or(&Map::new()))?,
            );
        }
        edit::touch(c, &mut keep, "cards", id)?;
        n += 1;
    }
    if n == 0 && skipped.0.iter().any(|s| s["why"] == "open") {
        return Err(user("error.request_open"));
    }
    let undo = if n == 0 { Value::Null } else { keep.done(c)? };
    Ok(json!({ "n": n, "skipped": skipped.0, "undo": undo }))
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = edit::id(args, "id")?;
    let book = Book::read(c)?;
    let r = book.request(id).ok_or_else(|| user("error.gone"))?;
    let given = &args["set"];
    let now = cards::request(&book, r);
    let mut set = Map::new();
    for (key, most, bad) in [
        ("who", 100, "bad.name"),
        ("who_ref", 100, "bad.name"),
        ("text", TEXT, "bad.text"),
        ("answer", TEXT, "bad.text"),
    ] {
        if given.get(key).is_some() {
            set.insert(key.into(), json!(long(given, key, most, bad)?));
        }
    }
    if let Some(v) = given.get("due").filter(|v| **v != now["due"]) {
        set.insert("due".into(), json!(due(v)?));
    }
    set.retain(|k, v| now[k.as_str()] != *v);
    if set.is_empty() {
        return Err(user("error.nothing"));
    }
    if let Some(found) = edit::conflict(args, &set, &now) {
        return Ok(found);
    }
    if let Some(answer) = set.get("answer").filter(|_| r.state != "solved") {
        let state = if answer == "" { "asked" } else { "answered" };
        set.insert("state".into(), json!(state));
    }
    let mut keep = Keep::default();
    edit::touch(c, &mut keep, "requests", id)?;
    edit::update(c, "requests", id, &set)?;
    let book = Book::read(c)?;
    let r = book.request(id).ok_or_else(|| user("error.gone"))?;
    Ok(json!({ "request": cards::request(&book, r), "undo": keep.done(c)? }))
}

pub fn solve(c: &Connection, args: &Value) -> Rpc {
    let id = edit::id(args, "id")?;
    let book = Book::read(c)?;
    let r = book.request(id).ok_or_else(|| user("error.gone"))?;
    if r.state == "solved" {
        return Err(user("error.nothing"));
    }
    let still = cards::request(&book, r)["still"].take();
    if args["force"] != true && still.as_array().is_some_and(|s| !s.is_empty()) {
        return Ok(json!({ "still": still }));
    }
    let mut keep = Keep::default();
    edit::touch(c, &mut keep, "requests", id)?;
    c.execute(
        "UPDATE requests SET state = 'solved', solved_at = ?2 WHERE id = ?1",
        (id, now_ms()),
    )?;
    Ok(json!({ "undo": keep.done(c)? }))
}

pub fn again(c: &Connection, args: &Value) -> Rpc {
    let (id, due) = (edit::id(args, "id")?, due(&args["due"])?);
    let card: i64 = one(c, "SELECT card FROM requests WHERE id = ?1", [id], |r| {
        r.get(0)
    })?
    .ok_or_else(|| user("error.gone"))?;
    if one(
        c,
        "SELECT 1 FROM requests WHERE card = ?1 AND state <> 'solved' AND id <> ?2",
        [card, id],
        |_| Ok(()),
    )?
    .is_some()
    {
        return Err(user("error.request_open"));
    }
    let mut keep = Keep::default();
    edit::touch(c, &mut keep, "requests", id)?;
    c.execute(
        "UPDATE requests SET state = 'asked', solved_at = NULL, due = ?2 WHERE id = ?1",
        (id, due),
    )?;
    Ok(json!({ "undo": keep.done(c)? }))
}

pub fn delete(c: &Connection, args: &Value) -> Rpc {
    let mut n = 0;
    for id in edit::ids(args, "ids")? {
        n += c.execute("DELETE FROM requests WHERE id = ?1", [id])?;
    }
    if n == 0 {
        return Err(user("error.gone"));
    }
    bump(c)?;
    Ok(json!({ "n": n }))
}

/// One reason in the words of a request.
pub fn say(env: &Env, why: &Value, currency: &str) -> String {
    let t = |key: &str, vars: &[(&str, String)]| env.texts.t(&env.lang, key, vars);
    let (code, vars) = (why["code"].as_str().unwrap_or_default(), &why["vars"]);
    let named = |of: &str| {
        vars[of]
            .as_str()
            .map(|v| t(&format!("{of}.{v}"), &[]))
            .unwrap_or_default()
    };
    match code {
        "custom" => vars["text"].as_str().unwrap_or_default().to_string(),
        "no_proof" => t("why.short_no_proof", &[("proof", named("proof"))]),
        _ => {
            let amount = vars["amount"]
                .as_i64()
                .map(|n| money::show(n, currency, &env.lang))
                .unwrap_or_default();
            t(
                &format!("why.{code}"),
                &[
                    ("field", named("field")),
                    ("amount", amount),
                    ("minutes", vars["minutes"].to_string()),
                ],
            )
        }
    }
}

fn reasons(env: &Env, card: &Card, own: &str) -> String {
    let said: Vec<String> = current(card)
        .map(|w| say(env, &w.json(), &card.currency))
        .chain((!own.is_empty()).then(|| own.to_string()))
        .collect();
    said.join(", ")
}

fn line(env: &Env, card: &Card, own: &str) -> String {
    let vars = [
        ("day", dates::show(&card.day, &env.lang, false)),
        ("shop", card.shop.clone()),
        (
            "amount",
            money::show(card.amount, &card.currency, &env.lang),
        ),
        ("reasons", reasons(env, card, own)),
    ];
    env.texts
        .t(&env.lang, "letter.line", &vars)
        .trim_end_matches([':', ' '])
        .to_string()
}

/// The letter as it is without the model.
pub fn plain(env: &Env, cards: &[&Card], who: &str, due: &str, own: &str) -> String {
    let t = |key: &str, vars: &[(&str, String)]| env.texts.t(&env.lang, key, vars);
    let first = if who.is_empty() {
        t("letter.to_all", &[])
    } else {
        t("letter.to", &[("who", who.into())])
    };
    let lead = t("letter.lead", &[("due", dates::show(due, &env.lang, true))]);
    let lines: Vec<String> = cards.iter().map(|c| line(env, c, own)).collect();
    format!(
        "{first}\n{lead}\n\n{}\n\n{}",
        lines.join("\n"),
        t("letter.end", &[])
    )
}

/// Every group of digits in a text, without the signs between thousands.
fn numbers(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = vec![String::new()];
    for (n, c) in chars.iter().enumerate() {
        let inside = matches!(c, ',' | '.' | '\u{202f}' | '\u{a0}')
            && n > 0
            && chars[n - 1].is_ascii_digit()
            && chars
                .get(n + 1..n + 4)
                .is_some_and(|next| next.iter().all(char::is_ascii_digit));
        if c.is_ascii_digit() {
            if let Some(last) = out.last_mut() {
                last.push(*c);
            }
        } else if !inside {
            out.push(String::new());
        }
    }
    out.retain(|n| !n.is_empty());
    out.iter()
        .map(|n| {
            Some(n.trim_start_matches('0'))
                .filter(|n| !n.is_empty())
                .unwrap_or("0")
                .to_string()
        })
        .collect()
}

/// A text of the model counts only when every shop and amount is in it and no number that is not in the plain letter.
fn is_true(text: &str, plain: &str, cards: &[&Card], env: &Env) -> bool {
    let known = numbers(plain);
    let said = numbers(text);
    let has = |all: &[String], part: &str| numbers(part).iter().all(|n| all.contains(n));
    said.iter().all(|n| known.contains(n))
        && cards.iter().all(|c| {
            text.contains(&c.shop)
                && has(&said, &money::show(c.amount, &c.currency, &env.lang))
                && has(&said, &dates::show(&c.day, &env.lang, false))
        })
}

pub fn write(app: &App, args: &Value) -> Rpc {
    let ids = edit::ids(args, "cards")?;
    let (due, who, own) = (
        due(&args["due"])?,
        long(args, "who", 100, "bad.name")?,
        long(args, "custom", 500, "bad.text")?,
    );
    let book = Book::read(&app.db()?)?;
    let cards: Vec<&Card> = ids.iter().filter_map(|id| book.card(*id)).collect();
    if cards.is_empty() {
        return Err(user("error.gone"));
    }
    let env = app.env();
    let plain = plain(&env, &cards, &who, &due, &own);
    let uses: Vec<Value> = cards
        .iter()
        .map(|c| json!({ "line": line(&env, c, &own) }))
        .collect();
    let input = json!({ "to": who, "due": dates::show(&due, &env.lang, true), "uses": uses, "note": own, "example": plain });
    let written = ask::letter(app, &input)
        .filter(|t| t.chars().count() <= TEXT && is_true(t, &plain, &cards, &env));
    let by = if written.is_some() { "model" } else { "rules" };
    Ok(json!({ "text": written.unwrap_or(plain), "by": by }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_a_text() {
        assert_eq!(
            numbers("12월 24일 9,000원, 1.234,50 €, 07"),
            ["12", "24", "9000", "1234", "50", "7"]
        );
        assert_eq!(numbers("2027-01-04"), ["2027", "1", "4"]);
    }
}
