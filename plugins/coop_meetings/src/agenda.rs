//! The items of a meeting: what each vote came to, their order, what is attached, and the usual items to begin with.
use crate::check::Book;
use crate::rules::{Rule, of_item};
use crate::store::{self, Item, Meeting, Undo, number, sql};
use crate::util::{Ctx, id, long, name, over, squeeze};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

const ATTACH_TOP: usize = 20;

/// What a vote came to.
pub struct Count {
    pub rule: Rule,
    pub present: i64,
    pub need: Option<i64>,
    pub missing: i64,
    pub result: &'static str,
}

pub fn count(book: &Book, here: &HashSet<i64>, i: &Item) -> Count {
    let t = &book.out.tally;
    let rule = of_item(&i.rule, &book.meeting);
    let present = t.sure - i.excluded.iter().filter(|e| here.contains(e)).count() as i64;
    let need = rule.need(if rule.all { t.voters } else { present }).filter(|_| present > 0);
    let sum = i.yes.zip(i.no).zip(i.abstain).map(|((y, n), a)| y + n + a);
    let result = match i.kind.as_str() {
        "report" => "report",
        "discuss" => "discuss",
        "other" => "other",
        _ if book.meeting.done && book.meeting.failed => "not_voted",
        _ if !t.settled() => "open",
        _ if t.state != "met" => "unmet",
        _ if present <= 0 => "nobody",
        _ => match (sum, need) {
            (Some(s), _) if s > present => "over",
            (Some(_), Some(n)) if i.yes.unwrap_or(0) >= n => "pass",
            (Some(_), _) => "fail",
            (None, _) => "fill",
        },
    };
    let counted = matches!(result, "pass" | "fail" | "fill" | "over");
    Count { rule, present, need: need.filter(|_| counted), missing: sum.filter(|_| matches!(result, "pass" | "fail")).map_or(0, |s| present - s), result }
}

/// The ids of everyone who counts as present.
pub fn here(book: &Book) -> HashSet<i64> {
    book.out.people.iter().map(|p| book.members[p.0].id).collect()
}

/// Attachments with their numbers, which go through the whole agenda.
fn attached(ctx: &Ctx, c: &Connection, i: &Item, no: &mut i64) -> Out<Vec<Value>> {
    let mut out = vec![];
    for a in &i.attach {
        *no += 1;
        let of = a["meeting"].as_i64();
        let name = match (a["kind"].as_str(), of) {
            (Some("accounts"), _) => ctx.say("doc.accounts_name"),
            (Some("previous"), Some(of)) => store::meetings(c, "", of.max(1))?.first().map_or_else(|| a["name"].as_str().unwrap_or_default().to_string(), |m| ctx.t("doc.title", &[("name", m.name.clone())])),
            _ => a["name"].as_str().unwrap_or_default().to_string(),
        };
        out.push(json!({ "kind": a["kind"], "name": name, "meeting": of, "no": *no }));
    }
    Ok(out)
}

pub fn clean_attach(c: &Connection, m: &Meeting, given: &Value) -> Out<Value> {
    let mut out: Vec<Value> = vec![];
    for a in given.as_array().into_iter().flatten() {
        let one = match a["kind"].as_str() {
            Some("accounts") => json!({ "kind": "accounts" }),
            Some("named") => json!({ "kind": "named", "name": name(a, "name")? }),
            Some("previous") => {
                let of = store::meeting(c, id(a, "meeting")?);
                match of {
                    Ok(p) if p.id != m.id && !p.board() => json!({ "kind": "previous", "meeting": p.id, "name": p.name }),
                    // The meeting was deleted since: its name is all that is left.
                    Err(_) if a["name"].is_string() => json!({ "kind": "named", "name": name(a, "name")? }),
                    _ => return Err(user("error.gone")),
                }
            }
            _ => return Err(user("error.kind")),
        };
        if !out.contains(&one) {
            out.push(one);
        }
    }
    if out.len() > ATTACH_TOP { Err(user("error.too_many")) } else { Ok(Value::Array(out)) }
}

pub fn items(ctx: &Ctx, c: &Connection, book: &Book) -> Out<Vec<Value>> {
    let here = here(book);
    let words: Vec<String> = ctx.list("defaults.special_words").iter().map(|w| squeeze(w)).filter(|w| !w.is_empty()).collect();
    let mut attach_no = 0;
    let mut out = vec![];
    for (at, i) in store::items(c, book.meeting.id)?.iter().enumerate() {
        let n = count(book, &here, i);
        let title = squeeze(&i.title);
        let hint = i.kind == "vote" && i.rule["as"] == "ordinary" && words.iter().any(|w| title.contains(w));
        let excluded: Vec<Value> = i.excluded.iter().filter_map(|e| book.member(*e)).map(|x| book.members[x].brief()).collect();
        out.push(json!({ "id": i.id, "no": at + 1, "title": i.title, "kind": i.kind, "rule": over(&n.rule.json(true), &json!({ "as": i.rule["as"].as_str().unwrap_or("ordinary") })),
            "detail": i.detail, "memo": i.memo, "yes": i.yes, "no_": i.no, "abstain": i.abstain, "excluded": excluded, "excluded_why": i.excluded_why,
            "attach": attached(ctx, c, i, &mut attach_no)?, "present": n.present, "need": n.need, "missing": n.missing, "result": n.result, "hint": hint, "v": i.v }));
    }
    Ok(out)
}

/// Other general meetings before this one, for the minutes of the last one.
fn previous(c: &Connection, m: &Meeting) -> Out<Vec<Value>> {
    let earlier = |p: &&Meeting| p.id != m.id && !p.board() && p.sample == m.sample && m.date.as_ref().zip(p.date.as_ref()).is_none_or(|(now, then)| then <= now);
    Ok(store::meetings(c, "ORDER BY date DESC, id DESC", 0)?.iter().filter(earlier).map(|p| json!({ "id": p.id, "name": p.name, "date": p.date })).collect())
}

pub fn list(ctx: &Ctx, c: &Connection, meeting: i64) -> Rpc {
    let book = Book::load(c, meeting)?;
    Ok(json!({ "tally": book.tally(), "items": items(ctx, c, &book)?, "previous": previous(c, &book.meeting)? }))
}

/// Refuses votes that add up to more than were present, once it is settled how many were.
pub fn hold_votes(ctx: &Ctx, c: &Connection, meeting: i64, ids: &[i64]) -> Out<()> {
    let book = Book::load(c, meeting)?;
    let over = items(ctx, c, &book)?.iter().any(|i| i["result"] == "over" && ids.contains(&i["id"].as_i64().unwrap_or(0)));
    if over { Err(user("error.votes_over")) } else { Ok(()) }
}

pub fn defaults(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let m = store::draft(c, id(args, "meeting")?)?;
    let all: &[(&str, &str)] = match m.kind.as_str() {
        "regular" => &[("last_minutes", "report"), ("audit", "report"), ("settlement", "vote"), ("budget", "vote"), ("loan", "vote")],
        "board" => &[("last_minutes", "report"), ("work", "report")],
        _ => &[("last_minutes", "report")],
    };
    let mut have: HashSet<String> = store::items(c, m.id)?.iter().map(|i| squeeze(&i.title)).collect();
    let mut pos = db::count(c, "SELECT coalesce(max(pos), 0) FROM items WHERE meeting = ?1", [m.id])?;
    let mut undo = Undo::new(c, m.id);
    let mut n = 0;
    for (key, kind) in all {
        let title = ctx.say(&format!("defaults.{key}"));
        if !have.insert(squeeze(&title)) {
            continue;
        }
        pos += 1;
        n += 1;
        undo.insert("items", &[("meeting", Sql::Integer(m.id)), ("pos", Sql::Integer(pos)), ("title", sql(&title)), ("kind", sql(kind)), ("rule", sql(r#"{"as":"ordinary"}"#))])?;
    }
    Ok(json!({ "n": n, "undo": undo.done()? }))
}

/// One step up or down among what is there now.
pub fn shift(c: &Connection, args: &Value) -> Rpc {
    let of = id(args, "id")?;
    let meeting: i64 = db::one(c, "SELECT meeting FROM items WHERE id = ?1", [of], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    store::draft(c, meeting)?;
    let mut all: Vec<i64> = store::items(c, meeting)?.iter().map(|i| i.id).collect();
    let at = all.iter().position(|i| *i == of).ok_or_else(|| user("error.gone"))?;
    let to = match args["by"].as_i64() {
        Some(-1) => at.checked_sub(1),
        Some(1) => Some(at + 1).filter(|t| *t < all.len()),
        _ => return Err(user("error.kind")),
    };
    if let Some(to) = to {
        all.swap(at, to);
        for (pos, i) in all.iter().enumerate() {
            store::update(c, "items", *i, &[("pos", Sql::Integer(pos as i64 + 1))])?;
        }
        db::bump(c)?;
    }
    Ok(json!({}))
}

/// Notes and votes for several items at once. A value that is not named stays.
pub fn fill(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let m = store::draft(c, id(args, "meeting")?)?;
    let all = store::items(c, m.id)?;
    if args["stamp"].as_str().is_some_and(|s| s != stamp(&all)) {
        return Ok(json!({ "changed": true }));
    }
    let mut undo = Undo::new(c, m.id);
    let mut done = vec![];
    for row in args["rows"].as_array().into_iter().flatten() {
        let i = all.iter().find(|i| row["id"] == i.id).ok_or_else(|| user("error.gone"))?;
        let mut cols = vec![("v", Sql::Integer(i.v + 1))];
        if !row["memo"].is_null() {
            cols.push(("memo", sql(&long(row, "memo", 20_000)?)));
        }
        for (key, column) in [("yes", "yes"), ("no_", "no"), ("abstain", "abstain")] {
            let n = crate::util::int(row, key).ok().filter(|n| n.is_none_or(|n| (0..=1_000_000).contains(&n))).ok_or_else(|| user("error.votes"))?;
            if n.is_some() && i.kind == "vote" {
                cols.push((column, number(n)));
            }
        }
        undo.update("items", i.id, &cols)?;
        done.push(i.id);
    }
    if done.is_empty() {
        return Err(user("error.nothing"));
    }
    hold_votes(ctx, c, m.id, &done)?;
    Ok(json!({ "n": done.len(), "undo": undo.done()? }))
}

/// Which items there are. When it is another one, an answer about the agenda came too late.
pub fn stamp(items: &[Item]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    for i in items {
        (i.id, &i.title, &i.kind).hash(&mut h);
    }
    format!("{:x}", h.finish())
}
