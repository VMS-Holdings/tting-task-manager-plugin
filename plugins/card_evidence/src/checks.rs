//! Card uses to look at again, and those a person found to be fine.
use crate::book::{Book, Card, Group};
use crate::cards;
use crate::undo::Keep;
use plugin_kit::db::{bump, count, put_setting};
use plugin_kit::now_ms;
use plugin_kit::rpc::{Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

fn cards_of<'a>(book: &'a Book, g: &Group) -> Vec<&'a Card> {
    g.cards.iter().filter_map(|id| book.card(*id)).collect()
}

fn json(book: &Book, g: &Group) -> Value {
    let all = cards_of(book, g);
    let equal = |of: fn(&Card) -> String| {
        all.len() > 1 && !of(all[0]).is_empty() && all.iter().all(|c| of(c) == of(all[0]))
    };
    let same: Vec<&str> = [
        ("shop", equal(|c| c.shop_key.clone())),
        ("amount", equal(|c| format!("{} {}", c.amount, c.currency))),
        ("day", equal(|c| c.day.clone())),
        ("time", equal(|c| c.time.clone().unwrap_or_default())),
        ("approval", equal(|c| c.approval.clone())),
    ]
    .into_iter()
    .filter_map(|(name, yes)| yes.then_some(name))
    .collect();
    let rows: Vec<Value> = all
        .iter()
        .zip(&g.files)
        .map(|(c, file)| {
            let file = file.and_then(|id| book.files.get(&id)).map(|f| json!({ "id": f.id, "kind": f.kind, "name": f.name, "doc_number": f.doc_number, "turn": f.turn, "picture": f.pages > 0 }));
            let project = cards::projects_of(book, c).first().map(|p| json!({ "id": p.id, "name": p.name, "color": p.color }));
            json!({ "id": c.id, "day": c.day, "time": c.time, "shop": c.shop, "amount": c.amount, "currency": c.currency, "approval": c.approval, "project": project, "file": file, "state": c.state })
        })
        .collect();
    json!({ "key": g.key(), "kind": g.kind, "how": g.how, "minutes": g.minutes, "n": all.len(), "amount": g.amount, "currency": all.first().map(|c| &c.currency), "same": same, "cards": rows })
}

pub fn list(book: &Book) -> Value {
    let mut cleared: Vec<_> = book.fine.iter().collect();
    cleared.sort_by_key(|(_, c)| std::cmp::Reverse(c.at));
    let cleared: Vec<Value> = cleared
        .into_iter()
        .map(|(g, c)| {
            let mut title: Vec<&str> = cards_of(book, g).iter().map(|c| c.shop.as_str()).collect();
            title.dedup();
            json!({ "key": c.key, "kind": g.kind, "title": title.join(", "), "why": c.why, "at": c.at })
        })
        .collect();
    json!({ "gap": book.gap, "groups": book.groups.iter().map(|g| json(book, g)).collect::<Vec<_>>(), "cleared": cleared })
}

pub fn fine(c: &Connection, args: &Value) -> Rpc {
    let (key, why) = (s(args, "key"), s(args, "why"));
    if why.chars().count() > 300 {
        return Err(user("bad.note"));
    }
    let book = Book::read(c)?;
    let group = book
        .groups
        .iter()
        .find(|g| g.key() == key)
        .ok_or_else(|| user("error.gone"))?;
    let mut keep = Keep::default();
    keep.hold(c, "cleared", &[json!(key)])?;
    c.execute("INSERT INTO cleared (key, seen, why, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (key) DO UPDATE SET seen = excluded.seen, why = excluded.why, at = excluded.at", (&key, &group.seen, &why, now_ms()))?;
    Ok(json!({ "undo": keep.done(c)? }))
}

pub fn back(c: &Connection, args: &Value) -> Rpc {
    let key = s(args, "key");
    if count(c, "SELECT count(*) FROM cleared WHERE key = ?1", [&key])? == 0 {
        return Err(user("error.gone"));
    }
    c.execute("DELETE FROM cleared WHERE key = ?1", [&key])?;
    bump(c)?;
    Ok(json!({}))
}

pub fn gap(c: &Connection, args: &Value) -> Rpc {
    let minutes = args["minutes"]
        .as_i64()
        .filter(|n| (5..=60).contains(n) && n % 5 == 0)
        .ok_or_else(|| user("bad.gap"))?;
    put_setting(c, "gap", &json!(minutes))?;
    bump(c)?;
    Ok(json!({}))
}
