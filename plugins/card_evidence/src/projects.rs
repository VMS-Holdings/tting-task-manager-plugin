//! The bundle of each project: its lines, what they add up to and what is missing.
use crate::book::{Book, Card, Project, Split};
use crate::edit::{self, Skipped};
use crate::undo::Keep;
use crate::{cards, purposes};
use plugin_kit::db::{bump, count};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const COLORS: i64 = 8;

pub fn json(p: &Project) -> Value {
    json!({ "id": p.id, "rev": p.rev, "name": p.name, "number": p.number, "start": p.start, "end": p.end, "open": p.open, "color": p.color })
}

/// The lines of a project, 0 for none, in a period by the day of use. The latest first.
pub fn lines<'a>(book: &'a Book, id: i64, args: &Value) -> Vec<(&'a Card, &'a Split)> {
    let (from, to) = (s(args, "from"), s(args, "to"));
    let mut out: Vec<_> = book
        .cards
        .iter()
        .filter(|c| {
            c.place == "list"
                && (from.is_empty() || c.day >= from)
                && (to.is_empty() || c.day <= to)
        })
        .flat_map(|c| c.splits.iter().map(move |s| (c, s)))
        .filter(|(_, s)| s.project.unwrap_or(0) == id)
        .collect();
    out.sort_by(|a, b| (b.0.when(), b.0.id, a.1.id).cmp(&(a.0.when(), a.0.id, b.1.id)));
    out
}

/// Whether a line still needs something before it can be settled.
pub fn is_short(card: &Card, line: &Split) -> bool {
    line.state == "open" && card.state != "ready"
}

/// `[{currency, amount, settled}]` of the lines that are not left out.
pub fn sums(lines: &[(&Card, &Split)]) -> Vec<Value> {
    let mut out: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for (card, line) in lines.iter().filter(|(_, l)| l.state != "excluded") {
        let sum = out.entry(&card.currency).or_default();
        sum.0 += line.amount;
        sum.1 += if line.state == "settled" {
            line.amount
        } else {
            0
        };
    }
    out.into_iter().map(|(currency, (amount, settled))| json!({ "currency": currency, "amount": amount, "settled": settled })).collect()
}

/// The card uses among the lines that miss something, each once.
pub fn short<'a>(lines: &[(&'a Card, &'a Split)]) -> Vec<&'a Card> {
    let mut out: Vec<&Card> = vec![];
    for (card, line) in lines {
        if is_short(card, line) && !out.iter().any(|o| o.id == card.id) {
            out.push(card);
        }
    }
    out
}

fn kept(lines: &[(&Card, &Split)]) -> usize {
    lines.iter().filter(|(_, l)| l.state != "excluded").count()
}

pub fn list(book: &Book, args: &Value) -> Rpc {
    let of = |id| {
        let lines = lines(book, id, args);
        json!({ "n": kept(&lines), "sums": sums(&lines), "short": short(&lines).len() })
    };
    let rows: Vec<Value> = book
        .projects
        .iter()
        .map(|p| {
            let mut row = json(p);
            if let (Some(row), Value::Object(more)) = (row.as_object_mut(), of(p.id)) {
                row.remove("rev");
                row.extend(more);
            }
            row
        })
        .collect();
    Ok(json!({ "rows": rows, "none": of(0) }))
}

pub fn one(book: &Book, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let project = book.project(Some(id));
    if id != 0 && project.is_none() {
        return Err(user("error.gone"));
    }
    let lines = lines(book, id, args);
    let mut uses: Vec<i64> = lines
        .iter()
        .filter(|(_, l)| l.state != "excluded")
        .map(|(c, _)| c.id)
        .collect();
    uses.dedup();
    let short: Vec<Value> = short(&lines)
        .iter()
        .map(
            |c| json!({ "card": c.id, "shop": c.shop, "day": c.day, "whys": cards::whys(&c.whys) }),
        )
        .collect();
    let rows: Vec<Value> = lines
        .iter()
        .map(|(c, l)| {
            let purpose = book.purpose(l.purpose).map_or("", |p| &p.name);
            json!({ "split": l.id, "card": c.id, "day": c.day, "shop": c.shop, "purpose": purpose, "note": l.note, "amount": l.amount, "whole": c.left, "currency": c.currency,
                "proofs": cards::proofs(book, c), "state": c.state, "line_state": l.state, "whys": cards::whys(&c.whys) })
        })
        .collect();
    Ok(
        json!({ "project": project.map(json), "n": kept(&lines), "cards": uses.len(), "sums": sums(&lines), "short": short, "lines": rows }),
    )
}

/// The values of a project that were given, checked one by one.
fn given(c: &Connection, args: &Value, id: i64) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    if let Some(v) = args.get("name") {
        out.insert("name".into(), purposes::name(c, "projects", v, id)?);
    }
    if args.get("number").is_some() {
        let number = s(args, "number");
        if number.chars().count() > 60 {
            return Err(user("bad.text"));
        }
        out.insert("number".into(), json!(number));
    }
    for key in ["start", "end"] {
        if let Some(v) = args.get(key) {
            out.insert(key.into(), edit::day(v)?);
        }
    }
    if let Some(v) = args["open"].as_bool() {
        out.insert("open".into(), json!(v));
    }
    if let Some(v) = args["color"].as_i64() {
        out.insert("color".into(), json!(v.rem_euclid(COLORS)));
    }
    Ok(out)
}

/// As the table names them.
fn columns(set: Map<String, Value>) -> Map<String, Value> {
    set.into_iter()
        .map(|(k, v)| {
            (
                if k == "start" || k == "end" {
                    format!("{k}_day")
                } else {
                    k
                },
                v,
            )
        })
        .collect()
}

fn in_order(start: &Value, end: &Value) -> Out<()> {
    match (start.as_str(), end.as_str()) {
        (Some(start), Some(end)) if start > end => Err(user("bad.period")),
        _ => Ok(()),
    }
}

/// The color the fewest projects have.
fn free_color(c: &Connection) -> Out<i64> {
    let mut best = (i64::MAX, 0);
    for color in 0..COLORS {
        best = best.min((
            count(c, "SELECT count(*) FROM projects WHERE color = ?1", [color])?,
            color,
        ));
    }
    Ok(best.1)
}

pub fn add(c: &Connection, args: &Value) -> Rpc {
    let mut set = given(c, args, 0)?;
    if !set.contains_key("name") {
        return Err(user("bad.name"));
    }
    in_order(&args["start"], &args["end"])?;
    if !set.contains_key("color") {
        set.insert("color".into(), json!(free_color(c)?));
    }
    let mut keep = Keep::default();
    let id = edit::insert(c, "projects", &columns(set))?;
    keep.made("projects", id);
    Ok(json!({ "id": id, "undo": keep.done(c)? }))
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = edit::id(args, "id")?;
    let book = Book::read(c)?;
    let now = json(book.project(Some(id)).ok_or_else(|| user("error.gone"))?);
    let mut set = given(c, &args["set"], id)?;
    set.retain(|k, v| now[k.as_str()] != *v);
    if set.is_empty() {
        return Err(user("error.nothing"));
    }
    if let Some(found) = edit::conflict(args, &set, &now) {
        return Ok(found);
    }
    in_order(
        set.get("start").unwrap_or(&now["start"]),
        set.get("end").unwrap_or(&now["end"]),
    )?;
    let mut keep = Keep::default();
    edit::touch(c, &mut keep, "projects", id)?;
    edit::update(c, "projects", id, &columns(set))?;
    let book = Book::read(c)?;
    Ok(json!({ "project": book.project(Some(id)).map(json), "undo": keep.done(c)? }))
}

pub fn delete(c: &Connection, args: &Value) -> Rpc {
    let id = edit::id(args, "id")?;
    if count(c, "SELECT count(*) FROM splits WHERE project = ?1", [id])? > 0 {
        return Err(user("error.in_use"));
    }
    if c.execute("DELETE FROM projects WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    bump(c)?;
    Ok(json!({}))
}

/// The lines that were picked. Those that are gone, or belong to a use that left the list, are skipped.
fn picked<'a>(
    book: &'a Book,
    args: &Value,
    skipped: &mut Skipped,
) -> Out<Vec<(&'a Card, &'a Split)>> {
    let mut out = vec![];
    for id in edit::ids(args, "splits")? {
        match book
            .cards
            .iter()
            .filter(|c| c.place == "list")
            .find_map(|c| Some((c, c.splits.iter().find(|s| s.id == id)?)))
        {
            Some(found) => out.push(found),
            None => skipped.add(id, "gone"),
        }
    }
    Ok(out)
}

/// Writes one column of the lines `of` answers no reason against.
fn each(
    c: &Connection,
    args: &Value,
    column: &str,
    v: &Value,
    against: impl Fn(&Card, &Split) -> Option<&'static str>,
) -> Rpc {
    let book = Book::read(c)?;
    let (mut keep, mut skipped, mut n) = (Keep::default(), Skipped::default(), 0);
    for (card, line) in picked(&book, args, &mut skipped)? {
        if let Some(why) = against(card, line) {
            skipped.add(line.id, why);
            continue;
        }
        edit::touch(c, &mut keep, "cards", card.id)?;
        keep.id(c, "splits", line.id)?;
        edit::update(
            c,
            "splits",
            line.id,
            &Map::from_iter([(column.to_string(), v.clone())]),
        )?;
        n += 1;
    }
    let undo = if n == 0 { Value::Null } else { keep.done(c)? };
    Ok(json!({ "n": n, "skipped": skipped.0, "undo": undo }))
}

fn closed(line: &Split) -> Option<&'static str> {
    (line.state != "open").then_some("settled")
}

pub fn move_lines(c: &Connection, args: &Value) -> Rpc {
    let to = args["project"].as_i64().filter(|p| *p != 0);
    if to.is_some() {
        let open: Option<bool> =
            plugin_kit::db::one(c, "SELECT open FROM projects WHERE id = ?1", [to], |r| {
                r.get(0)
            })?;
        if !open.ok_or_else(|| user("error.gone"))? {
            return Err(user("bad.project_closed"));
        }
    }
    each(c, args, "project", &json!(to), |_, l| {
        closed(l).or((l.project == to).then_some("open"))
    })
}

/// Why a line cannot be settled at all.
pub fn never(card: &Card) -> Option<&'static str> {
    if card
        .whys
        .iter()
        .any(|w| matches!(w.code, "no_purpose" | "no_field"))
    {
        Some("blank")
    } else if card.diff() != 0 {
        Some("diff")
    } else {
        None
    }
}

/// The open lines that were picked: ready ones, ones that miss something, ones that cannot be settled.
pub type Sorted<'a> = [Vec<(&'a Card, &'a Split)>; 3];

pub fn sorted<'a>(book: &'a Book, args: &Value) -> Out<Sorted<'a>> {
    let mut out: Sorted = Default::default();
    for (card, line) in picked(book, args, &mut Skipped::default())?
        .into_iter()
        .filter(|(_, l)| l.state == "open")
    {
        out[if never(card).is_some() {
            2
        } else {
            usize::from(card.state != "ready")
        }]
        .push((card, line));
    }
    Ok(out)
}

pub fn settle(c: &Connection, args: &Value) -> Rpc {
    let how = s(args, "how");
    if !["ask", "ready", "all"].contains(&how.as_str()) {
        return Err(user("error.failed"));
    }
    if how == "ask" {
        let book = Book::read(c)?;
        let [ready, short, never] = sorted(&book, args)?;
        if !short.is_empty() || !never.is_empty() {
            let told = |all: &[(&Card, &Split)]| {
                all.iter().map(|(c, l)| json!({ "split": l.id, "shop": c.shop, "day": c.day, "whys": cards::whys(&c.whys) })).collect::<Vec<_>>()
            };
            return Ok(
                json!({ "ready": ready.iter().map(|(_, l)| l.id).collect::<Vec<_>>(), "short": told(&short), "never": told(&never) }),
            );
        }
    }
    each(c, args, "state", &json!("settled"), |card, l| {
        closed(l)
            .or(never(card))
            .or((how != "all" && card.state != "ready").then_some("open"))
    })
}

pub fn exclude(c: &Connection, args: &Value) -> Rpc {
    each(c, args, "state", &json!("excluded"), |_, l| closed(l))
}

pub fn reopen(c: &Connection, args: &Value) -> Rpc {
    each(c, args, "state", &json!("open"), |_, l| {
        (l.state == "open").then_some("open")
    })
}
