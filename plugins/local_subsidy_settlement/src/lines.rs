//! The bank lines, and beside them the spendings that are only in the books: finding them and saying what each one is.
use crate::bank::{self, MEMO};
use crate::money::{self, A};
use crate::project::weights;
use crate::store::{self, Book, Line, Spending, bad, clip, conflict, date, given, gone, int, list, refuse, text, tr};
use crate::table::LINES;
use crate::undo::{Keep, new_id};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

pub const PAGE: usize = 200;

/// A row of the list, by its place in the book.
#[derive(Clone, Copy)]
pub enum Item {
    Line(usize),
    /// In the books, not yet paid.
    Unpaid(usize),
}

/// By day. What has not been paid stands behind the bank's lines of its day.
pub fn items(b: &Book) -> impl Iterator<Item = Item> + '_ {
    let mut lines = (0..b.lines.len()).peekable();
    let mut unpaid = (0..b.spendings.len()).filter(|n| b.spendings[*n].line.is_none()).peekable();
    std::iter::from_fn(move || match (lines.peek(), unpaid.peek()) {
        (Some(l), Some(u)) if b.spendings[*u].date < b.lines[*l].date => unpaid.next().map(Item::Unpaid),
        (Some(_), _) => lines.next().map(Item::Line),
        (None, _) => unpaid.next().map(Item::Unpaid),
    })
}

fn spent_in<'a>(b: &'a Book, item: &'a Item) -> &'a [usize] {
    match item {
        Item::Line(n) => b.paid_by(b.lines[*n].id),
        Item::Unpaid(n) => std::slice::from_ref(n),
    }
}

/// Was what this row paid for cancelled?
pub fn state(b: &Book, item: Item) -> &'static str {
    let of = spent_in(b, &item);
    if of.iter().all(|n| b.cancelled[*n] == [0; 3]) {
        "none"
    } else if of.iter().all(|n| b.net(*n) == [0; 3]) {
        "cancelled"
    } else {
        "partial"
    }
}

/// Can the suggestion be taken together with all others? A refund cannot: somebody has to say what came back.
pub fn takes(b: &Book, l: &Line) -> bool {
    match l.guessed() {
        "" | "refund" | "none" => false,
        "spend" => guessed_category(b, l).is_some(),
        _ => true,
    }
}

fn guessed_category(b: &Book, l: &Line) -> Option<i64> {
    let id = l.guess.as_ref()?["category"].as_i64()?;
    // Without a rate there is nothing to divide it by, so a person has to.
    b.category(id).filter(|n| money::sum(&weights(&b.p, &b.categories[*n])) > 0).map(|_| id)
}

/// How much of a line is not in the books yet.
pub fn open_amount(b: &Book, l: &Line) -> i64 {
    match l.kind.as_str() {
        "spend" | "refund" => l.money_in + l.money_out - b.linked(l),
        "none" => l.money_out,
        _ => 0,
    }
}

pub fn row(env: &Env, b: &Book, item: Item) -> Value {
    let part = |n: &usize| {
        let (x, net) = (&b.spendings[*n], b.net(*n));
        json!({ "id": x.id, "category": x.category, "name": b.category_name(x.category), "text": x.text, "party": x.party, "amount": net, "total": money::sum(&net) })
    };
    let of = spent_in(b, &item);
    let spent: Vec<Value> = of.iter().map(part).collect();
    let over = of.iter().filter_map(|n| b.category(b.spendings[*n].category)).any(|k| b.over(k) > 0);
    match item {
        Item::Line(n) => {
            let l = &b.lines[n];
            let guess = l.guess.as_ref().filter(|_| l.kind == "none").map(|g| {
                let why = if g["by"] == "rule" { tr(env, &s(g, "why"), &[("word", s(g, "word"))]) } else { s(g, "why") };
                let category = guessed_category(b, l);
                json!({ "kind": g["kind"], "by": g["by"], "why": why, "category": category, "name": category.map_or("", |k| b.category_name(k)), "text": s(g, "text") })
            });
            json!({ "key": l.id.to_string(), "type": "line", "id": l.id, "rev": l.rev, "account": l.account, "date": l.date, "time": l.time, "memo": l.memo, "party": l.party,
                "in": l.money_in, "out": l.money_out, "balance": l.balance, "kind": l.kind, "note": l.note, "gap": b.gaps[n], "spent": spent, "linked": b.linked(l),
                "left": open_amount(b, l), "guess": guess, "state": state(b, item), "over": over })
        }
        Item::Unpaid(n) => {
            let x = &b.spendings[n];
            json!({ "key": format!("e{}", x.id), "type": "spending", "id": x.id, "rev": x.rev, "account": null, "date": x.date, "time": "", "memo": x.text, "party": x.party,
                "in": 0, "out": money::sum(&x.amount), "balance": null, "kind": "spend", "note": "", "gap": null, "spent": spent, "linked": 0, "left": 0, "guess": null,
                "state": state(b, item), "over": over })
        }
    }
}

pub fn key(b: &Book, item: Item) -> String {
    match item {
        Item::Line(n) => b.lines[n].id.to_string(),
        Item::Unpaid(n) => format!("e{}", b.spendings[n].id),
    }
}

// ---------- reading ----------

pub fn read(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    let day = |k: &str| if s(a, k).is_empty() { Ok(None) } else { date(a, k).map(Some) };
    let (from, to, q) = (day("from")?, day("to")?, s(a, "q").to_lowercase());
    let (account, category, min, max) = (a["account"].as_i64(), a["category"].as_i64(), a["min"].as_i64(), a["max"].as_i64());
    let only: Option<HashSet<&str>> = given(a, "only").map(|_| list(a, "only").iter().filter_map(Value::as_str).collect());
    let show = a["show"].as_str().unwrap_or("all");
    if !["all", "todo", "unpaid", "cancel"].contains(&show) {
        return Err(bad("show"));
    }
    let has = |t: &str| t.to_lowercase().contains(&q);
    let fits = |i: &Item| {
        let (on, amount, own, texts) = match i {
            Item::Line(n) => (&b.lines[*n].date, b.lines[*n].money_in + b.lines[*n].money_out, Some(b.lines[*n].account), [&b.lines[*n].memo, &b.lines[*n].party, &b.lines[*n].note]),
            Item::Unpaid(n) => (&b.spendings[*n].date, money::sum(&b.spendings[*n].amount), None, [&b.spendings[*n].text, &b.spendings[*n].party, &b.spendings[*n].number]),
        };
        let shown = match show {
            "todo" => matches!(i, Item::Line(n) if b.lines[*n].kind == "none"),
            "unpaid" => matches!(i, Item::Unpaid(_)),
            "cancel" => state(&b, *i) != "none",
            _ => true,
        };
        shown
            && account.is_none_or(|x| own == Some(x))
            && from.as_ref().is_none_or(|x| on >= x)
            && to.as_ref().is_none_or(|x| on <= x)
            && min.is_none_or(|x| amount >= x)
            && max.is_none_or(|x| amount <= x)
            && category.is_none_or(|x| spent_in(&b, i).iter().any(|n| b.spendings[*n].category == x))
            && only.as_ref().is_none_or(|x| x.contains(key(&b, *i).as_str()))
            && (q.is_empty() || texts.iter().any(|t| has(t)) || spent_in(&b, i).iter().any(|n| has(&b.spendings[*n].text) || has(&b.spendings[*n].party) || has(&b.spendings[*n].number)))
    };
    let found: Vec<Item> = items(&b).filter(fits).collect();
    let (money_in, money_out) = found.iter().fold((0, 0), |(i, o), x| match x {
        Item::Line(n) => (i + b.lines[*n].money_in, o + b.lines[*n].money_out),
        // Beside bank lines it would count twice once its line is there.
        Item::Unpaid(n) => (i, o + if show == "unpaid" { money::sum(&b.spendings[*n].amount) } else { 0 }),
    });
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let rows: Vec<Value> = found.iter().skip(offset).take(PAGE).map(|i| row(env, &b, *i)).collect();
    Ok(json!({ "more": found.len().saturating_sub(offset) > rows.len(), "rows": rows, "total": found.len(), "in": money_in, "out": money_out }))
}

fn cancel_json(b: &Book, n: usize) -> Value {
    let k = &b.cancels[n];
    json!({ "id": k.id, "rev": k.rev, "spending": k.spending, "line": k.line, "date": k.date, "amount": k.amount })
}

pub fn spending(b: &Book, n: usize) -> Value {
    let x = &b.spendings[n];
    json!({ "id": x.id, "rev": x.rev, "line": x.line, "date": x.date, "text": x.text, "party": x.party, "pay": x.pay, "number": x.number, "category": x.category,
        "name": b.category_name(x.category), "amount": x.amount, "cancelled": b.cancelled[n], "net": b.net(n), "total": money::sum(&x.amount), "denied": x.denied, "opinion": x.opinion,
        "cancels": b.cancels_of(x.id).iter().map(|k| cancel_json(b, *k)).collect::<Vec<_>>() })
}

/// One row with everything that hangs on it. None when it is gone.
pub fn detail_of(env: &Env, b: &Book, key: &str) -> Option<Value> {
    let item = match key.strip_prefix('e') {
        None => Item::Line(b.line(key.parse().ok()?)?),
        Some(id) => {
            let n = b.spending(id.parse().ok()?)?;
            // It was paid since, so its line has taken its place.
            b.spendings[n].line.and_then(|l| b.line(l)).map_or(Item::Unpaid(n), Item::Line)
        }
    };
    let spendings: Vec<Value> = spent_in(b, &item).iter().map(|n| spending(b, *n)).collect();
    let back = match item {
        Item::Line(n) => b.back_on(b.lines[n].id),
        Item::Unpaid(_) => &[],
    };
    let refunds: Vec<Value> =
        back.iter().filter_map(|k| Some(json!({ "cancel": cancel_json(b, *k), "spending": spending(b, b.spending(b.cancels[*k].spending)?) }))).collect();
    Some(json!({ "row": row(env, b, item), "spendings": spendings, "refunds": refunds }))
}

pub fn detail(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    detail_of(env, &b, &s(a, "key")).ok_or_else(gone)
}

/// What the screen read of a line, to put beside what it was about to save.
pub fn now(c: &Connection, env: &Env, project: i64, key: &str) -> Out<Value> {
    detail_of(env, &Book::load(c, project)?, key).ok_or_else(gone)
}

// ---------- changing ----------

/// The lines of `rows` `[{id, rev}]`. All of them have to be as they were read, or nothing is changed.
fn asked(c: &Connection, env: &Env, a: &Value) -> Out<(i64, Vec<Line>)> {
    let rows = list(a, "rows");
    if rows.is_empty() || rows.len() > LINES {
        return Err(refuse("error.nothing", json!({})));
    }
    let (mut out, mut stale, mut of, mut seen) = (vec![], vec![], None, HashSet::new());
    for r in rows {
        let (project, l) = store::line(c, int(r, "id")?)?;
        if *of.get_or_insert(project) != project || a["project"].as_i64().is_some_and(|p| p != project) {
            return Err(bad("rows"));
        }
        if r["rev"].as_i64() != Some(l.rev) {
            stale.push(l.id);
        } else if seen.insert(l.id) {
            out.push(l);
        }
    }
    let project = of.unwrap_or_default();
    if !stale.is_empty() {
        let b = Book::load(c, project)?;
        let rows: Vec<Value> = stale.iter().take(PAGE).filter_map(|id| b.line(*id)).map(|n| row(env, &b, Item::Line(n))).collect();
        return Err(conflict(json!({ "rows": rows })));
    }
    Ok((project, out))
}

/// Takes what is in the books off a line. The spendings stay and are not paid any more.
fn unlink(c: &Connection, keep: &mut Keep, line: i64) -> Out<usize> {
    let mut n = 0;
    for x in store::spendings_of(c, line)? {
        keep.touch("spendings", x.id)?;
        c.execute("UPDATE spendings SET line = NULL WHERE id = ?1", [x.id])?;
        n += 1;
    }
    for k in store::cancels_by(c, "line", line)? {
        keep.touch("cancels", k.id)?;
        keep.touch("spendings", k.spending)?;
        c.execute("UPDATE cancels SET line = NULL WHERE id = ?1", [k.id])?;
        n += 1;
    }
    Ok(n)
}

fn set_kind(c: &Connection, keep: &mut Keep, l: &Line, kind: &str) -> Out<usize> {
    keep.touch("lines", l.id)?;
    c.prepare_cached("UPDATE lines SET kind = ?1, guess = NULL WHERE id = ?2")?.execute((kind, l.id))?;
    if l.kind == kind { Ok(0) } else { unlink(c, keep, l.id) }
}

pub fn kind(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    if !bank::is_kind(&kind) {
        return Err(bad("kind"));
    }
    let (project, lines) = asked(c, env, a)?;
    let mut keep = Keep::new(c, Some(project));
    let mut unlinked = 0;
    for l in &lines {
        bank::must_fit(&kind, l.money_in > 0)?;
        unlinked += set_kind(c, &mut keep, l, &kind)?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "n": lines.len(), "unlinked": unlinked, "undo": keep.done()? }))
}

/// Puts what is not in the books yet of a line under a category, divided as the category is.
fn book(c: &Connection, keep: &mut Keep, project: i64, l: &Line, category: i64, by: A, said: &str) -> Out<()> {
    keep.touch("lines", l.id)?;
    c.execute("UPDATE lines SET kind = 'spend', guess = NULL WHERE id = ?1", [l.id])?;
    let mut left = l.money_out;
    for x in store::spendings_of(c, l.id)? {
        left -= money::sum(&x.amount);
        keep.touch("spendings", x.id)?;
        // What was cancelled or not accepted was said fund by fund, so those parts stay as they are.
        let fixed = x.denied != [0; 3] || !store::cancels_by(c, "spending", x.id)?.is_empty();
        let to = if fixed { x.amount } else { money::by_weight(money::sum(&x.amount), by).ok_or_else(no_rate)? };
        c.execute("UPDATE spendings SET category = ?1, a1 = ?2, a2 = ?3, a3 = ?4 WHERE id = ?5", (category, to[0], to[1], to[2], x.id))?;
    }
    if left > 0 {
        let to = money::by_weight(left, by).ok_or_else(no_rate)?;
        let text = if said.is_empty() { &l.memo } else { said };
        let party = if l.party.is_empty() { &l.memo } else { &l.party };
        let row = Spending {
            id: new_id(c, "spendings")?,
            rev: 1,
            project,
            line: Some(l.id),
            date: l.date.clone(),
            text: clip(text, crate::spend::TEXT),
            party: clip(party, crate::spend::PARTY),
            pay: "transfer".into(),
            number: String::new(),
            category,
            amount: to,
            denied: [0; 3],
            opinion: String::new(),
        };
        crate::spend::insert(c, &row)?;
        keep.added("spendings", row.id);
    }
    Ok(())
}

fn no_rate() -> plugin_kit::rpc::Fault {
    refuse("error.no_rate", json!({}))
}

pub fn category(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (project, lines) = asked(c, env, a)?;
    let p = store::project(c, project)?;
    let all = store::categories(c, project)?;
    let k = all.iter().find(|k| Some(k.id) == a["category"].as_i64()).ok_or_else(|| store::refuse_at("category", "error.no_category", json!({})))?;
    let mut keep = Keep::new(c, Some(project));
    for l in &lines {
        bank::must_fit("spend", l.money_in > 0)?;
        if l.kind != "spend" {
            unlink(c, &mut keep, l.id)?;
        }
        book(c, &mut keep, project, l, k.id, weights(&p, k), "")?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "n": lines.len(), "undo": keep.done()? }))
}

/// Takes suggestions: all of them, or those of `rows`.
pub fn take(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let project = int(a, "project")?;
    let b = Book::load(c, project)?;
    let spend = a["spend"].as_bool().unwrap_or(false);
    let chosen: Option<BTreeSet<i64>> = given(a, "rows").map(|_| asked(c, env, a).map(|x| x.1.iter().map(|l| l.id).collect())).transpose()?;
    let mut keep = Keep::new(c, Some(project));
    let mut n = 0;
    for l in b.lines.iter().filter(|l| l.kind == "none" && l.guess.is_some() && chosen.as_ref().is_none_or(|x| x.contains(&l.id))) {
        let kind = l.guessed();
        // A single refund may be taken as one, and is matched with its spending later.
        if !(takes(&b, l) || chosen.is_some() && !kind.is_empty()) || kind == "spend" && !spend || !bank::fits(kind, l.money_in > 0) {
            continue;
        }
        match guessed_category(&b, l).filter(|_| kind == "spend").and_then(|id| b.category(id)) {
            Some(k) => {
                let said = l.guess.as_ref().map(|g| s(g, "text")).unwrap_or_default();
                book(c, &mut keep, project, l, b.categories[k].id, weights(&b.p, &b.categories[k]), &said)?;
            }
            None => {
                set_kind(c, &mut keep, l, kind)?;
            }
        }
        n += 1;
    }
    let left = b.lines.iter().filter(|l| l.kind == "none" && l.guess.is_some()).count() - n;
    db::bump(c)?;
    Ok(json!({ "ok": true, "n": n, "left": left, "undo": keep.done()? }))
}

/// Throws suggestions away.
pub fn drop(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (project, lines) = asked(c, env, a)?;
    let mut keep = Keep::new(c, Some(project));
    for l in &lines {
        keep.touch("lines", l.id)?;
        c.execute("UPDATE lines SET guess = NULL WHERE id = ?1", [l.id])?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "n": lines.len(), "undo": keep.done()? }))
}

pub fn delete(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (project, lines) = asked(c, env, a)?;
    let mut keep = Keep::new(c, Some(project));
    for l in &lines {
        unlink(c, &mut keep, l.id)?;
        keep.delete("lines", l.id)?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "n": lines.len(), "undo": keep.done()? }))
}

pub fn save(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (project, l) = store::line(c, int(a, "id")?)?;
    if a["rev"].as_i64() != Some(l.rev) {
        let b = Book::load(c, project)?;
        return Err(conflict(b.line(l.id).map(|n| row(env, &b, Item::Line(n))).unwrap_or_default()));
    }
    let on = if given(a, "date").is_some() { date(a, "date")? } else { l.date.clone() };
    let memo = text(a, "memo", MEMO)?.unwrap_or(l.memo);
    let party = text(a, "party", 200)?.unwrap_or(l.party);
    let note = text(a, "note", 1000)?.unwrap_or(l.note);
    c.execute("UPDATE lines SET date = ?1, memo = ?2, party = ?3, note = ?4, rev = rev + 1 WHERE id = ?5", (&on, memo, party, note, l.id))?;
    if on != l.date {
        // What was booked on the day of the line goes with it. The day a card was used stays.
        c.execute("UPDATE spendings SET date = ?1, rev = rev + 1 WHERE line = ?2 AND date = ?3", (&on, l.id, &l.date))?;
        c.execute("UPDATE cancels SET date = ?1, rev = rev + 1 WHERE line = ?2 AND date = ?3", (&on, l.id, &l.date))?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}
