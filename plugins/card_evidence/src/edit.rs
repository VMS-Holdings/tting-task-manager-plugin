//! Changes to card uses and their lines. The screen and the tools call the same functions, each inside one transaction.
use crate::book::{Book, Card, KINDS, Split};
use crate::undo::{Keep, cell};
use crate::{cards, dates, money, rules};
use plugin_kit::db::{all, one};
use plugin_kit::now_ms;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};

/// Card uses one call can change.
pub const MOST: usize = 200;

/// What was left out of a change, and why.
#[derive(Default)]
pub struct Skipped(pub Vec<Value>);

impl Skipped {
    pub fn add(&mut self, id: i64, why: &str) {
        self.0.push(json!({ "id": id, "why": why }));
    }
}

/// The ids of a list argument, each once.
pub fn ids(args: &Value, key: &str) -> Out<Vec<i64>> {
    let mut out: Vec<i64> = vec![];
    for id in args[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
    {
        if !out.contains(&id) {
            out.push(id);
        }
        if out.len() > MOST {
            return Err(user("error.too_many"));
        }
    }
    if out.is_empty() {
        Err(user("error.nothing_picked"))
    } else {
        Ok(out)
    }
}

/// The id of something that must be there.
pub fn id(args: &Value, key: &str) -> Out<i64> {
    args[key].as_i64().ok_or_else(|| user("error.gone"))
}

/// The columns come from the code and never from the caller.
pub fn update(c: &Connection, table: &str, id: i64, set: &Map<String, Value>) -> Out<()> {
    let names: Vec<String> = set
        .keys()
        .enumerate()
        .map(|(n, k)| format!("{k} = ?{}", n + 2))
        .collect();
    let names = if names.is_empty() {
        String::new()
    } else {
        format!(", {}", names.join(", "))
    };
    c.execute(
        &format!("UPDATE {table} SET id = id{names} WHERE id = ?1"),
        params_from_iter([json!(id)].iter().chain(set.values()).map(cell)),
    )?;
    Ok(())
}

pub fn insert(c: &Connection, table: &str, set: &Map<String, Value>) -> Out<i64> {
    let marks = (1..=set.len())
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    c.execute(
        &format!(
            "INSERT INTO {table} ({}) VALUES ({marks})",
            set.keys().cloned().collect::<Vec<_>>().join(", ")
        ),
        params_from_iter(set.values().map(cell)),
    )?;
    Ok(c.last_insert_rowid())
}

/// Counts a change of a row, so that an undo of an earlier one sees it.
pub fn touch(c: &Connection, keep: &mut Keep, table: &'static str, id: i64) -> Out<()> {
    keep.id(c, table, id)?;
    c.execute(
        &format!("UPDATE {table} SET rev = rev + 1 WHERE id = ?1"),
        [id],
    )?;
    Ok(())
}

/// The fields somebody else changed since the window was opened. `now` and `set` are written the same way.
pub fn conflict(args: &Value, set: &Map<String, Value>, now: &Value) -> Option<Value> {
    if args["force"] == true {
        return None;
    }
    let found: Vec<Value> = set
        .iter()
        .filter(|(k, mine)| {
            args["base"]
                .get(k.as_str())
                .is_some_and(|was| *was != now[k.as_str()])
                && now[k.as_str()] != **mine
        })
        .map(|(k, mine)| json!({ "field": k, "was": args["base"][k], "now": now[k], "mine": mine }))
        .collect();
    (!found.is_empty()).then(|| json!({ "conflict": found }))
}

fn text(v: &Value, most: usize, bad: &str) -> Out<Value> {
    let text = v.as_str().unwrap_or_default().trim();
    if text.chars().count() > most {
        Err(user(bad))
    } else {
        Ok(json!(text))
    }
}

pub fn day(v: &Value) -> Out<Value> {
    match v.as_str().map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(Value::Null),
        Some(t) => dates::day(t)
            .map(|d| json!(dates::iso(d)))
            .ok_or_else(|| user("bad.day")),
    }
}

pub fn time(v: &Value) -> Out<Value> {
    match v.as_str().map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(Value::Null),
        Some(t) if dates::is_time(t) => Ok(json!(t)),
        Some(_) => Err(user("bad.time")),
    }
}

fn amount(v: &Value) -> Out<Value> {
    match v {
        Value::Null => Ok(Value::Null),
        v => v
            .as_i64()
            .filter(|n| n.abs() < money::MOST)
            .map(Value::from)
            .ok_or_else(|| user("bad.amount")),
    }
}

fn one_of(v: &Value, of: &[&str]) -> Out<Value> {
    if v.as_str().is_some_and(|v| of.contains(&v)) {
        Ok(v.clone())
    } else {
        Err(user("error.failed"))
    }
}

const FACTS: [&str; 16] = [
    "kind",
    "day",
    "time",
    "shop",
    "issuer",
    "number",
    "approval",
    "amount",
    "currency",
    "supply",
    "vat",
    "abroad",
    "status",
    "biz_number",
    "tax_type",
    "trade",
];

/// The values of a card use that were given, checked one by one.
fn facts(given: &Value) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for key in FACTS {
        let Some(v) = given.get(key) else { continue };
        let v = match key {
            "kind" => one_of(v, &KINDS)?,
            "status" => one_of(v, &["approved", "canceled", "purchased"])?,
            "day" => {
                let on = day(v)?;
                let on = on.as_str().ok_or_else(|| user("bad.day"))?.to_string();
                if on > dates::iso(dates::today()) {
                    return Err(user("bad.future"));
                }
                json!(on)
            }
            "time" => time(v)?,
            "shop" => Some(text(v, 100, "bad.shop")?)
                .filter(|t| t != "")
                .ok_or_else(|| user("bad.shop"))?,
            "number" => json!(rules::mask(v.as_str().unwrap_or_default())),
            "amount" => Some(amount(v)?)
                .filter(|n| !n.is_null() && *n != 0)
                .ok_or_else(|| user("bad.amount"))?,
            "supply" | "vat" => amount(v)?,
            "currency" => {
                let code = s(given, key).to_uppercase();
                money::digits(&code).ok_or_else(|| user("bad.currency"))?;
                json!(code)
            }
            "abroad" => json!(v == true),
            _ => text(
                v,
                if key == "trade" {
                    60
                } else if key == "issuer" {
                    40
                } else {
                    30
                },
                "bad.text",
            )?,
        };
        out.insert(key.into(), v);
    }
    Ok(out)
}

/// The amount is the supply and the tax together: one of them is enough, and two have to add up.
fn sums(
    set: &mut Map<String, Value>,
    amount: i64,
    supply: Option<i64>,
    vat: Option<i64>,
) -> Out<()> {
    let given = |k: &str| set.get(k).map(Value::as_i64);
    let (supply, vat) = match (given("supply"), given("vat")) {
        (None, None) => (supply, vat),
        (Some(s), Some(v)) => (s, v),
        (Some(s), None) => (s, if s.is_some() { None } else { vat }),
        (None, Some(v)) => (if v.is_some() { None } else { supply }, v),
    };
    let (supply, vat) = match (supply, vat) {
        (Some(s), Some(v)) if s + v != amount => return Err(user("bad.sum")),
        (Some(s), None) => (Some(s), Some(amount - s)),
        (None, Some(v)) => (Some(amount - v), Some(v)),
        both => both,
    };
    set.insert("supply".into(), json!(supply));
    set.insert("vat".into(), json!(vat));
    Ok(())
}

/// A card use that is not there yet, with its one line when money was spent.
pub fn put(c: &Connection, set: &mut Map<String, Value>) -> Out<i64> {
    let amount = set["amount"].as_i64().unwrap_or(0);
    let (supply, vat) = (
        set.get("supply").and_then(Value::as_i64),
        set.get("vat").and_then(Value::as_i64),
    );
    sums(set, amount, supply, vat)?;
    set.insert("at".into(), json!(now_ms()));
    let id = insert(c, "cards", set)?;
    if amount > 0 {
        c.execute("INSERT INTO splits (card, pos, posted, amount, supply, vat) VALUES (?1, 0, ?2, ?3, ?4, ?5)", (id, set["day"].as_str(), amount, set["supply"].as_i64(), set["vat"].as_i64()))?;
    }
    Ok(id)
}

pub fn add(c: &Connection, args: &Value) -> Rpc {
    let mut set = facts(args)?;
    for (key, bad) in [
        ("shop", "bad.shop"),
        ("day", "bad.day"),
        ("amount", "bad.amount"),
        ("currency", "bad.currency"),
    ] {
        if !set.contains_key(key) {
            return Err(user(bad));
        }
    }
    let mut keep = Keep::default();
    let id = put(c, &mut set)?;
    keep.made("cards", id);
    Ok(json!({ "id": id, "undo": keep.done(c)? }))
}

/// Makes the lines of a card fit what is left of it: a single line follows the amount, and every line gets its tax again.
/// True when an amount asked back had to go down with its line.
pub fn recount(c: &Connection, keep: &mut Keep, id: i64) -> Out<bool> {
    let Some((amount, vat)) = one(
        c,
        "SELECT amount, vat FROM cards WHERE id = ?1",
        [id],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)),
    )?
    else {
        return Ok(false);
    };
    let refunds = all(
        c,
        "SELECT amount, vat FROM cards WHERE original = ?1",
        [id],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)),
    )?;
    let left = rules::left(amount, refunds.iter().map(|r| r.0));
    let vat = rules::left_vat(
        vat,
        amount,
        left,
        &refunds.iter().map(|r| r.1).collect::<Vec<_>>(),
    );
    type Line = (i64, i64, Option<i64>, bool);
    let mut lines: Vec<Line> = all(
        c,
        "SELECT id, amount, claim, nondeduct FROM splits WHERE card = ?1 ORDER BY pos, id",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    if let [line] = lines.as_mut_slice() {
        line.1 = left;
    }
    let taxes = rules::taxes(
        vat,
        left,
        &lines.iter().map(|l| (l.1, l.3)).collect::<Vec<_>>(),
    );
    let mut lowered = false;
    for ((line, amount, claim, _), (supply, vat)) in lines.into_iter().zip(taxes) {
        let above = claim.is_some_and(|c| c > amount.max(0));
        lowered |= above;
        keep.id(c, "splits", line)?;
        c.execute(
            "UPDATE splits SET amount = ?2, claim = ?3, supply = ?4, vat = ?5 WHERE id = ?1",
            (line, amount, claim.filter(|_| !above), supply, vat),
        )?;
    }
    Ok(lowered)
}

/// What a person can write in a line, to compare two states of it.
fn written(s: &Value) -> Value {
    let or = |k: &str, empty: Value| if s[k].is_null() { empty } else { s[k].clone() };
    let claim = if s["claim_own"] == false || s["claim"] == s["amount"] {
        Value::Null
    } else {
        s["claim"].clone()
    };
    json!([
        s["id"],
        s["purpose"],
        s["project"],
        or("user", json!("")),
        or("user_ref", json!("")),
        s["posted"],
        or("note", json!("")),
        s["amount"],
        claim,
        or("nondeduct", json!(false))
    ])
}

fn all_written(lines: &Value) -> Vec<Value> {
    lines
        .as_array()
        .into_iter()
        .flatten()
        .map(written)
        .collect()
}

/// A line to save: its id when it is there already, and its columns.
type Line = (Option<i64>, Map<String, Value>);

/// Checks the lines somebody wrote against what is there, and gives them as they are stored.
fn lines(book: &Book, card: &Card, given: &Value, left: i64) -> Out<Vec<Line>> {
    let given = given
        .as_array()
        .filter(|g| rules::LINES.contains(&g.len()))
        .ok_or_else(|| user("bad.lines"))?;
    let mut out = vec![];
    for g in given {
        let old: Option<&Split> = g["id"]
            .as_i64()
            .and_then(|id| card.splits.iter().find(|s| s.id == id));
        let amount = if given.len() == 1 {
            left
        } else {
            g["amount"]
                .as_i64()
                .filter(|n| (1..money::MOST).contains(n))
                .ok_or_else(|| user("bad.line_amount"))?
        };
        let own = g["claim"]
            .as_i64()
            .filter(|n| g["claim_own"] == true || (g["claim_own"].is_null() && *n != amount));
        // An amount asked back that nobody touched goes down with its line. One that was typed has to fit.
        let claim = match own {
            Some(n) if n > amount.max(0) && old.is_some_and(|o| o.claimed() == n) => Some(n),
            Some(n) if n < 0 || n > amount.max(0) => return Err(user("bad.claim")),
            own => own.filter(|n| *n != amount),
        };
        let (purpose, project) = (
            g["purpose"].as_i64(),
            g["project"].as_i64().filter(|p| *p != 0),
        );
        choices(book, card, purpose, project)?;
        let line = json!({ "purpose": purpose, "project": project, "user": text(&g["user"], 100, "bad.name")?, "user_ref": text(&g["user_ref"], 100, "bad.name")?,
            "posted": day(&g["posted"])?, "note": text(&g["note"], 300, "bad.note")?, "amount": amount, "claim": claim, "nondeduct": g["nondeduct"] == true });
        out.push((
            old.map(|o| o.id),
            line.as_object().cloned().unwrap_or_default(),
        ));
    }
    Ok(out)
}

/// A project that has ended stays where it is, and nothing new goes to it.
pub fn choices(book: &Book, card: &Card, purpose: Option<i64>, project: Option<i64>) -> Out<()> {
    if purpose.is_some() && book.purpose(purpose).is_none() {
        return Err(user("error.gone"));
    }
    if project.is_some() {
        let p = book.project(project).ok_or_else(|| user("error.gone"))?;
        if !p.open && !card.splits.iter().any(|s| s.project == project) {
            return Err(user("bad.project_closed"));
        }
    }
    Ok(())
}

/// In a card with settled lines the others can still get a purpose or a project, and nothing that moves an amount.
fn keeps_settled(card: &Card, new: &[(Option<i64>, Map<String, Value>)]) -> bool {
    let closed: Vec<&Split> = card.splits.iter().filter(|s| s.state != "open").collect();
    let same = |s: &&Split| {
        let now = json!({ "purpose": s.purpose, "project": s.project, "user": s.user, "user_ref": s.user_ref, "posted": s.posted, "note": s.note, "amount": s.amount, "claim": s.claim.filter(|c| *c != s.amount), "nondeduct": s.nondeduct });
        new.iter()
            .any(|(id, line)| *id == Some(s.id) && json!(line) == now)
    };
    let amounts = || {
        card.splits.len() == new.len()
            && card.splits.iter().all(|s| {
                new.iter()
                    .any(|(id, line)| *id == Some(s.id) && line["amount"] == s.amount)
            })
    };
    closed.iter().all(same) && (!card.locked() || amounts())
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let book = Book::read(c)?;
    let card = book.card(id).ok_or_else(|| user("error.gone"))?;
    let now = cards::detail(&book, card);
    let mut set = facts(&args["set"])?;
    set.retain(|k, v| now[k.as_str()] != *v);
    let given = args["set"]
        .get("splits")
        .filter(|g| all_written(g) != all_written(&now["splits"]));
    if set.is_empty() && given.is_none() {
        return Err(user("error.nothing"));
    }
    if card.locked() && (!set.is_empty() || card.splits.iter().all(|s| s.state != "open")) {
        return Err(user("error.locked"));
    }
    let mut found = conflict(args, &set, &now)
        .map(|v| v["conflict"].as_array().cloned().unwrap_or_default())
        .unwrap_or_default();
    if let Some(mine) = given
        && args["force"] != true
        && args["base"]
            .get("splits")
            .is_some_and(|was| all_written(was) != all_written(&now["splits"]))
    {
        found.push(json!({ "field": "splits", "was": args["base"]["splits"], "now": now["splits"], "mine": mine }));
    }
    if !found.is_empty() {
        return Ok(json!({ "conflict": found }));
    }

    let mut keep = Keep::default();
    let amount = set
        .get("amount")
        .and_then(Value::as_i64)
        .unwrap_or(card.amount);
    if ["amount", "supply", "vat"]
        .iter()
        .any(|k| set.contains_key(*k))
    {
        sums(&mut set, amount, card.supply, card.vat)?;
    }
    let turned = (amount > 0) != (card.amount > 0);
    let currency = set.contains_key("currency");
    if !card.refunds.is_empty() && (turned || currency) {
        return Err(user(if turned { "bad.amount" } else { "bad.currency" }));
    }
    if card.original.is_some() && (turned || currency) {
        return Err(user("bad.original"));
    }
    touch(c, &mut keep, "cards", id)?;
    update(c, "cards", id, &set)?;
    if turned {
        for line in &card.splits {
            keep.id(c, "splits", line.id)?;
        }
        c.execute("DELETE FROM splits WHERE card = ?1", [id])?;
        if amount > 0 {
            c.execute("INSERT INTO splits (card, pos, posted, amount) VALUES (?1, 0, coalesce(?2, ?3), ?4)", (id, set.get("day").and_then(Value::as_str), &card.day, amount))?;
            keep.made("splits", c.last_insert_rowid());
        }
    } else if let Some(given) = given {
        if card.is_refund() {
            return Err(user("bad.lines"));
        }
        let new = lines(&book, card, given, card.left + amount - card.amount)?;
        if card.splits.iter().any(|s| s.state != "open") && !keeps_settled(card, &new) {
            return Err(user("error.locked"));
        }
        for old in card
            .splits
            .iter()
            .filter(|s| new.iter().all(|(id, _)| *id != Some(s.id)))
        {
            keep.id(c, "splits", old.id)?;
            c.execute("DELETE FROM splits WHERE id = ?1", [old.id])?;
        }
        for (pos, (line, mut set)) in new.into_iter().enumerate() {
            set.insert("pos".into(), json!(pos));
            match line {
                Some(line) => {
                    keep.id(c, "splits", line)?;
                    update(c, "splits", line, &set)?;
                }
                None => {
                    set.insert("card".into(), json!(id));
                    keep.made("splits", insert(c, "splits", &set)?);
                }
            }
        }
    } else if let Some(on) = set.get("day").and_then(Value::as_str) {
        // The day it is booked is the day of the use until a person says another.
        for line in card
            .splits
            .iter()
            .filter(|s| s.posted.as_ref() == Some(&card.day))
        {
            keep.id(c, "splits", line.id)?;
            c.execute("UPDATE splits SET posted = ?2 WHERE id = ?1", (line.id, on))?;
        }
    }
    let lowered = if card.locked() {
        false
    } else {
        recount(c, &mut keep, id)?
    };
    if let Some(original) = card.original {
        if book.card(original).is_some_and(Card::locked) {
            return Err(user("error.locked_original"));
        }
        touch(c, &mut keep, "cards", original)?;
        recount(c, &mut keep, original)?;
    }
    drop_suggestion(c, &mut keep, id)?;
    let undo = keep.done(c)?;
    let book = Book::read(c)?;
    let card = book.card(id).ok_or_else(|| user("error.gone"))?;
    Ok(json!({ "card": cards::detail(&book, card), "lowered": lowered, "undo": undo }))
}

/// An offer is over when the card has all it offers.
fn drop_suggestion(c: &Connection, keep: &mut Keep, card: i64) -> Out<()> {
    let over = one(
        c,
        "SELECT 1 FROM suggestions g WHERE g.card = ?1 AND NOT EXISTS (SELECT 1 FROM splits s WHERE s.card = g.card AND (s.purpose IS NULL OR s.project IS NULL))",
        [card],
        |_| Ok(()),
    )?;
    if over.is_some() {
        keep.id(c, "suggestions", card)?;
        c.execute("DELETE FROM suggestions WHERE card = ?1", [card])?;
    }
    Ok(())
}

/// Writes the given values into the one open line of a card.
fn fill_line(c: &Connection, keep: &mut Keep, card: &Card, set: &Map<String, Value>) -> Out<()> {
    let line = card.splits.first().ok_or_else(|| user("error.gone"))?;
    touch(c, keep, "cards", card.id)?;
    keep.id(c, "splits", line.id)?;
    update(c, "splits", line.id, set)?;
    drop_suggestion(c, keep, card.id)
}

/// Why a card use cannot take values meant for many.
fn unfit(card: Option<&Card>) -> Option<&'static str> {
    let Some(card) = card else {
        return Some("gone");
    };
    if card.is_refund() {
        Some("refund")
    } else if card.splits.iter().any(|s| s.state != "open") {
        Some("settled")
    } else if card.splits.len() > 1 {
        Some("split")
    } else {
        None
    }
}

pub fn fill(c: &Connection, args: &Value) -> Rpc {
    let ids = ids(args, "ids")?;
    let given = &args["set"];
    let mut set = Map::new();
    for key in ["purpose", "project"] {
        if let Some(id) = given[key].as_i64().filter(|id| *id != 0) {
            set.insert(key.into(), json!(id));
        }
    }
    for (key, most, bad) in [("user", 100, "bad.name"), ("note", 300, "bad.note")] {
        let v = text(&given[key], most, bad)?;
        if v != "" {
            set.insert(key.into(), v);
        }
    }
    if set.contains_key("user") {
        set.insert(
            "user_ref".into(),
            text(&given["user_ref"], 100, "bad.name")?,
        );
    }
    let posted = day(&given["posted"])?;
    if !posted.is_null() {
        set.insert("posted".into(), posted);
    }
    let dry = args["dry"] == true;
    if set.is_empty() && !dry {
        return Err(user("error.nothing"));
    }
    let book = Book::read(c)?;
    let (mut keep, mut skipped, mut n) = (Keep::default(), Skipped::default(), 0);
    for id in ids {
        let card = book.card(id);
        if let Some(why) = unfit(card) {
            skipped.add(id, why);
            continue;
        }
        let Some(card) = card else { continue };
        choices(
            &book,
            card,
            set.get("purpose").and_then(Value::as_i64),
            set.get("project").and_then(Value::as_i64),
        )?;
        n += 1;
        if !dry {
            fill_line(c, &mut keep, card, &set)?;
        }
    }
    let undo = if dry || n == 0 {
        Value::Null
    } else {
        keep.done(c)?
    };
    Ok(json!({ "n": n, "skipped": skipped.0, "undo": undo }))
}

pub fn take(c: &Connection, args: &Value) -> Rpc {
    let ids = ids(args, "ids")?;
    let book = Book::read(c)?;
    let (mut keep, mut skipped, mut n) = (Keep::default(), Skipped::default(), 0);
    for id in ids {
        let card = book.card(id);
        let offer = book.suggestions.get(&id);
        if let Some(why) = unfit(card).or(offer.is_none().then_some("gone")) {
            skipped.add(id, why);
            continue;
        }
        let (Some(card), Some(offer)) = (card, offer) else {
            continue;
        };
        let mut set = Map::new();
        if let Some(purpose) = offer.purpose.filter(|_| card.splits[0].purpose.is_none()) {
            set.insert("purpose".into(), json!(purpose));
        }
        if let Some(project) = offer.project.filter(|_| card.splits[0].project.is_none()) {
            set.insert("project".into(), json!(project));
        }
        // The project may have ended since it was offered.
        if set.is_empty()
            || choices(
                &book,
                card,
                None,
                set.get("project").and_then(Value::as_i64),
            )
            .is_err()
        {
            skipped.add(id, "changed");
            continue;
        }
        fill_line(c, &mut keep, card, &set)?;
        keep.id(c, "suggestions", id)?;
        c.execute("DELETE FROM suggestions WHERE card = ?1", [id])?;
        n += 1;
    }
    let undo = if n == 0 { Value::Null } else { keep.done(c)? };
    Ok(json!({ "n": n, "skipped": skipped.0, "undo": undo }))
}

fn set_original(c: &Connection, keep: &mut Keep, refund: i64, original: Option<i64>) -> Out<()> {
    touch(c, keep, "cards", refund)?;
    c.execute(
        "UPDATE cards SET original = ?2 WHERE id = ?1",
        (refund, original),
    )?;
    Ok(())
}

fn put_place(c: &Connection, keep: &mut Keep, id: i64, place: &str) -> Out<()> {
    touch(c, keep, "cards", id)?;
    c.execute("UPDATE cards SET place = ?2 WHERE id = ?1", (id, place))?;
    Ok(())
}

/// Takes a purchase that is no longer refunded whole back to the list, with the refunds that stay with it.
fn back_to_list(c: &Connection, keep: &mut Keep, id: i64) -> Out<()> {
    let away = all(
        c,
        "SELECT id FROM cards WHERE (id = ?1 OR original = ?1) AND place = 'canceled'",
        [id],
        |r| r.get::<_, i64>(0),
    )?;
    for id in away {
        put_place(c, keep, id, "list")?;
    }
    Ok(())
}

pub fn move_to(c: &Connection, args: &Value) -> Rpc {
    let ids = ids(args, "ids")?;
    let place = s(args, "place");
    if !["list", "canceled", "own"].contains(&place.as_str()) {
        return Err(user("error.failed"));
    }
    let book = Book::read(c)?;
    let (mut keep, mut skipped) = (Keep::default(), Skipped::default());
    let mut going: Vec<i64> = vec![];
    for id in ids {
        let Some(card) = book.card(id) else {
            skipped.add(id, "gone");
            continue;
        };
        let root = book.card(card.original.unwrap_or(id)).unwrap_or(card);
        if card.locked() || root.locked() {
            skipped.add(id, "settled");
        } else if args["pairs"] == false {
            going.push(id);
        } else {
            going.extend([root.id].iter().chain(&root.refunds));
        }
    }
    going.sort_unstable();
    going.dedup();
    let mut again = vec![];
    for card in going.iter().filter_map(|id| book.card(*id)) {
        put_place(c, &mut keep, card.id, &place)?;
        for (refund, original) in card
            .original
            .map(|o| (card.id, o))
            .into_iter()
            .chain(card.refunds.iter().map(|r| (*r, card.id)))
        {
            // A pair that is torn apart is no pair any more. One that was canceled whole comes back as the two rows it was.
            let whole = place == "list" && book.card(original).is_some_and(|o| o.left == 0);
            if whole || !going.contains(&refund) || !going.contains(&original) {
                set_original(c, &mut keep, refund, None)?;
                again.push(original);
            }
        }
    }
    for id in again {
        touch(c, &mut keep, "cards", id)?;
        recount(c, &mut keep, id)?;
    }
    let undo = if going.is_empty() {
        Value::Null
    } else {
        keep.done(c)?
    };
    Ok(json!({ "n": going.len(), "skipped": skipped.0, "undo": undo }))
}

/// Takes a refund to its original, or away from it. A purchase that was refunded whole goes to the canceled ones, both rows.
/// True when it did.
pub fn tie(c: &Connection, keep: &mut Keep, refund: i64, original: Option<i64>) -> Out<bool> {
    let bad = || user("bad.original");
    let find = |id: i64| {
        one(
            c,
            "SELECT amount, currency, original, place FROM cards WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
    };
    let settled = |id: i64| {
        one(
            c,
            "SELECT 1 FROM splits WHERE card = ?1 AND state <> 'open' LIMIT 1",
            [id],
            |_| Ok(()),
        )
    };
    let me = find(refund)?.ok_or_else(|| user("error.gone"))?;
    if me.0 >= 0 {
        return Err(bad());
    }
    for old in me.2.into_iter().filter(|old| Some(*old) != original) {
        if settled(old)?.is_some() {
            return Err(user("error.locked_original"));
        }
        set_original(c, keep, refund, None)?;
        // Without the refund it is a purchase again.
        if find(old)?.is_some_and(|o| o.3 == "canceled") {
            back_to_list(c, keep, old)?;
            put_place(c, keep, refund, "list")?;
        }
        touch(c, keep, "cards", old)?;
        recount(c, keep, old)?;
    }
    let Some(original) = original.filter(|o| Some(*o) != me.2) else {
        return Ok(false);
    };
    let to = find(original)?.ok_or_else(|| user("error.gone"))?;
    if to.0 <= 0 || to.1 != me.1 || to.2.is_some() || to.3 == "canceled" {
        return Err(bad());
    }
    if settled(original)?.is_some() {
        return Err(user("error.locked_original"));
    }
    set_original(c, keep, refund, Some(original))?;
    touch(c, keep, "cards", original)?;
    let together = all(
        c,
        "SELECT id, amount FROM cards WHERE original = ?1",
        [original],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )?;
    let whole = rules::left(to.0, together.iter().map(|t| t.1)) == 0;
    if whole {
        for id in together.iter().map(|t| t.0).chain([original]) {
            put_place(c, keep, id, "canceled")?;
        }
    } else {
        put_place(c, keep, refund, &to.3)?;
    }
    recount(c, keep, original)?;
    Ok(whole)
}

pub fn link(c: &Connection, args: &Value) -> Rpc {
    let refund = id(args, "id")?;
    let mut keep = Keep::default();
    let moved = tie(c, &mut keep, refund, args["original"].as_i64())?;
    Ok(json!({ "moved": moved, "undo": keep.done(c)? }))
}

/// Which card uses can go, and why the others cannot.
pub fn deletable<'a>(book: &'a Book, ids: &[i64]) -> (Vec<&'a Card>, Skipped) {
    let (mut out, mut skipped) = (vec![], Skipped::default());
    for id in ids {
        match book.card(*id) {
            None => skipped.add(*id, "gone"),
            Some(card) if card.splits.iter().any(|s| s.state == "settled") => {
                skipped.add(*id, "settled")
            }
            Some(card)
                if card
                    .original
                    .and_then(|o| book.card(o))
                    .is_some_and(Card::locked) =>
            {
                skipped.add(*id, "settled")
            }
            Some(card) => out.push(card),
        }
    }
    (out, skipped)
}

pub fn delete(c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c)?;
    let (going, skipped) = deletable(&book, &ids(args, "ids")?);
    let mut keep = Keep::default();
    for card in &going {
        c.execute("DELETE FROM cards WHERE id = ?1", [card.id])?;
        for id in card.original.iter().chain(&card.refunds) {
            touch(c, &mut keep, "cards", *id)?;
            recount(c, &mut keep, *id)?;
            back_to_list(c, &mut keep, *id)?;
        }
    }
    plugin_kit::db::bump(c)?;
    Ok(json!({ "n": going.len(), "skipped": skipped.0 }))
}
