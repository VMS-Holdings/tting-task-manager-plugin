//! What to buy and what was bought: putting on, buying, taking back, changing, and the screen's whole state.
use crate::day;
use crate::goods::{OTHER, order};
use crate::rpc::{Out, Rpc, user};
use crate::store::{Change, Ctx, DISH_MAX, Item, NAME_MAX, NOTE_MAX, QTY_MAX, clean, letters, mark};
use crate::{aisles, amount, check, db, due};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const LIST_MAX: usize = 300;
const BOUGHT_SHOWN: usize = 30;

/// Who says where a thing belongs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum By {
    User,
    /// Found by a model. It never overrides the person.
    Ai,
    /// An assistant the person told to move it.
    Told,
}

#[derive(Default)]
pub struct New {
    pub name: String,
    /// Known already, as for what is suggested again.
    pub key: Option<String>,
    pub qty: String,
    pub note: String,
    pub mark: String,
    pub aisle: Option<(String, By)>,
    pub dish: String,
    pub sample: bool,
}

/// What one act put on the list: new lines, and lines that were there with their quantity before.
#[derive(Default)]
pub struct Tally {
    pub added: Vec<i64>,
    pub was: Vec<(i64, String)>,
}

impl Tally {
    pub fn json(&self, x: &Ctx) -> Rpc {
        let mut added = vec![];
        for id in &self.added {
            added.extend(x.item(*id)?.map(|i| json!({ "id": i.id, "name": i.name, "qty": i.qty })));
        }
        let (mut raised, mut same) = (vec![], vec![]);
        for (id, before) in &self.was {
            let Some(i) = x.item(*id)? else { continue };
            if i.qty == *before {
                same.push(json!({ "id": i.id, "name": i.name }));
            } else {
                raised.push(json!({ "id": i.id, "name": i.name, "before": before, "after": i.qty }));
            }
        }
        Ok(json!({ "added": added, "raised": raised, "same": same, "undo": null }))
    }
}

pub fn more_urgent(a: &str, b: &str) -> String {
    let rank = |m: &str| ["must", "", "maybe"].iter().position(|x| *x == m);
    if rank(b) < rank(a) { b } else { a }.to_string()
}

/// The two quantities as one, or None when that would be too long to keep.
pub fn sum(lang: &str, a: &str, b: &str) -> Option<String> {
    let both = amount::plus(lang, a, b);
    (letters(&both) <= QTY_MAX).then_some(both)
}

fn fuse(x: &Ctx, into: &mut Item, from: &Item) -> Out<()> {
    into.qty = sum(&x.e.lang, &into.qty, &from.qty).ok_or_else(|| user("error.qty_long"))?;
    into.mark = more_urgent(&into.mark, &from.mark);
    let mut dishes: Vec<&str> = into.dish.split(", ").filter(|d| !d.is_empty()).collect();
    for d in from.dish.split(", ").filter(|d| !d.is_empty()) {
        if !dishes.contains(&d) {
            dishes.push(d);
        }
    }
    into.dish = clean(&dishes.join(", "), DISH_MAX);
    into.sample = into.sample && from.sample;
    Ok(())
}

fn room(x: &Ctx) -> Out<()> {
    if db::count(x.c, "SELECT count(*) FROM items WHERE state = 'to_buy'", [])? >= LIST_MAX as i64 {
        return Err(user("error.full"));
    }
    Ok(())
}

/// Remembers where a thing belongs.
fn remember(ch: &mut Change, key: &str, name: &str, aisle: &str, by: By) -> Out<()> {
    let mine = ch.x.chosen(key)?.is_some();
    if by == By::Ai && mine {
        return Ok(());
    }
    ch.thing(key, Some(name), |t| (t.aisle, t.by_user) = (Some(aisle.into()), by == By::User || (by == By::Told && mine)))
}

/// Remembers the aisle and moves every line of this thing there.
pub fn settle(ch: &mut Change, key: &str, name: &str, aisle: &str, by: By) -> Out<()> {
    remember(ch, key, name, aisle, by)?;
    for i in ch.x.listed_of(key)?.into_iter().filter(|i| i.aisle != aisle) {
        ch.save(&Item { aisle: aisle.into(), ..i })?;
    }
    Ok(())
}

/// Puts one thing on the list, onto the line that is the same thing with the same note when there is one.
pub fn put(ch: &mut Change, tally: &mut Tally, n: New) -> Out<()> {
    let x = ch.x;
    let key = n.key.unwrap_or_else(|| x.key(&n.name));
    let mut aisle = x.place(&key, &n.name)?;
    let mut chosen = None;
    if let Some((id, by)) = n.aisle
        && x.aisle_exists(&id)?
    {
        let first = x.chosen(&key)?.filter(|_| by == By::Ai);
        if first.is_none() && (by != By::Ai || (id != OTHER && id != aisle)) {
            chosen = Some((id.clone(), by));
        }
        aisle = first.unwrap_or(id);
    }
    let new = Item { name: n.name, key, qty: n.qty, note: n.note, mark: n.mark, aisle, dish: n.dish, sample: n.sample, added_at: x.now.ms, ..Item::default() };
    if let Some(old) = x.twin(&new.key, &new.note, 0)? {
        let mut both = old.clone();
        fuse(x, &mut both, &new)?;
        if !tally.added.contains(&old.id) && !tally.was.iter().any(|w| w.0 == old.id) {
            tally.was.push((old.id, old.qty.clone()));
        }
        if both != old {
            ch.save(&both)?;
            ch.know(&new.key, &new.name, new.sample)?;
        }
    } else {
        room(x)?;
        tally.added.push(ch.insert(new.clone())?);
        ch.know(&new.key, &new.name, new.sample)?;
    }
    match chosen {
        Some((id, By::Ai)) => remember(ch, &new.key, &new.name, &id, By::Ai),
        Some((id, by)) => settle(ch, &new.key, &new.name, &id, by),
        None => Ok(()),
    }
}

/// Reads a text by the simple rules and puts it on the list.
pub fn add_text(ch: &mut Change, text: &str) -> Rpc {
    if letters(text) > 50_000 {
        return Err(user("error.too_long"));
    }
    let [must, maybe] = ch.x.marks();
    let lines = amount::quick(&ch.x.e.lang, text, [&must, &maybe]);
    if lines.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut tally = Tally::default();
    for l in lines {
        put(ch, &mut tally, New { name: l.name, qty: l.qty, note: l.note, mark: l.mark, ..New::default() })?;
    }
    let (_, preview) = ch.x.draft()?;
    ch.x.put_draft("", &preview)?;
    ch.draft = Some(json!({ "text": text }));
    tally.json(ch.x)
}

pub fn add_items(ch: &mut Change, rows: &Value) -> Rpc {
    let mut tally = Tally::default();
    for r in rows.as_array().into_iter().flatten() {
        let name = clean(r["name"].as_str().unwrap_or_default(), NAME_MAX);
        if name.is_empty() {
            continue;
        }
        let qty = clean(r["qty"].as_str().unwrap_or_default(), QTY_MAX);
        let key = match r["key"].as_str() {
            Some(k) if ch.x.thing(k)?.is_some() => Some(k.to_string()),
            _ => None,
        };
        put(ch, &mut tally, New { name, key, qty: if amount::is_zero(&qty) { String::new() } else { qty }, ..New::default() })?;
    }
    if tally.added.is_empty() && tally.was.is_empty() {
        return Err(user("error.nothing"));
    }
    tally.json(ch.x)
}

fn mark_bought(ch: &mut Change, i: Item) -> Out<()> {
    let now = ch.x.now;
    let key = i.key.clone();
    ch.save(&Item { on: Some((day::write(now.today), now.ms)), hidden: false, ..i })?;
    ch.thing(&key, None, |t| t.rest_until = None)
}

/// What is bought already or gone is passed over.
pub fn buy(ch: &mut Change, ids: &[i64]) -> Out<Vec<Item>> {
    let mut done = vec![];
    for id in ids {
        if let Some(i) = ch.x.item(*id)?.filter(|i| i.on.is_none()) {
            mark_bought(ch, i.clone())?;
            done.push(i);
        }
    }
    Ok(done)
}

/// Bought by name: the line on the list if there is one, else a purchase of its own. True when it was on the list.
pub fn buy_named(ch: &mut Change, name: &str, qty: &str) -> Out<bool> {
    let x = ch.x;
    let key = x.key(name);
    let mut lines = x.listed_of(&key)?;
    let plain = lines.iter().position(|i| i.note.is_empty()).unwrap_or(0);
    if !lines.is_empty() {
        let mut i = lines.swap_remove(plain);
        if !qty.is_empty() && qty != i.qty {
            (i.qty, i.sample) = (qty.into(), false);
        }
        mark_bought(ch, i)?;
        return Ok(true);
    }
    let aisle = x.place(&key, name)?;
    let on = Some((day::write(x.now.today), x.now.ms));
    ch.insert(Item { name: name.into(), key: key.clone(), qty: qty.into(), aisle, on, added_at: x.now.ms, ..Item::default() })?;
    ch.know(&key, name, false)?;
    ch.thing(&key, None, |t| t.rest_until = None)?;
    Ok(false)
}

/// Back on the list. Soon after it was bought the purchase never happened; later it is bought once more and the record stays.
pub fn unbuy(ch: &mut Change, id: i64) -> Out<String> {
    let x = ch.x;
    let i = x.item(id)?.ok_or_else(|| user("error.gone"))?;
    let Some((_, at)) = i.on else { return Ok(i.name) };
    let slip = x.now.ms - at <= due::HALF_DAY;
    let kept = x.thing(&i.key)?.and_then(|t| t.aisle).is_some() || !x.aisle_exists(&i.aisle)?;
    let mut back = Item { on: None, hidden: false, ..i.clone() };
    if kept {
        back.aisle = x.place(&i.key, &i.name)?;
    }
    if !slip {
        (back.dish, back.added_at) = (String::new(), x.now.ms);
    }
    if let Some(mut twin) = x.twin(&i.key, &i.note, id)? {
        fuse(x, &mut twin, &back)?;
        ch.save(&twin)?;
        if slip {
            ch.delete(id)?;
        }
        return Ok(i.name);
    }
    room(x)?;
    if slip { ch.save(&back)? } else { ch.insert(back).map(|_| ())? }
    Ok(i.name)
}

/// Takes lines off the list without buying them.
pub fn remove(ch: &mut Change, ids: &[i64]) -> Out<Vec<Item>> {
    let mut gone = vec![];
    for id in ids {
        if let Some(i) = ch.x.item(*id)?.filter(|i| i.on.is_none()) {
            ch.delete(*id)?;
            gone.push(i);
        }
    }
    Ok(gone)
}

#[derive(Debug, Default)]
pub struct Patch {
    pub name: Option<String>,
    pub qty: Option<String>,
    pub note: Option<String>,
    pub mark: Option<String>,
    pub aisle: Option<String>,
}

impl Patch {
    pub fn read(v: &Value) -> Self {
        let text = |k: &str, max| v[k].as_str().map(|s| clean(s, max));
        Patch {
            name: text("name", NAME_MAX),
            qty: text("qty", QTY_MAX),
            note: text("note", NOTE_MAX),
            mark: v["mark"].as_str().and_then(mark).map(String::from),
            aisle: v["aisle"].as_str().map(String::from),
        }
    }
}

#[derive(Debug)]
pub enum Edited {
    Saved,
    Changed(Item),
    Gone,
    Bought,
    Bad { name: Option<&'static str>, qty: Option<&'static str> },
    /// It would be the same as this other line, which would then hold `after`.
    Same { other: Item, after: String },
}

impl Edited {
    pub fn json(&self) -> Value {
        match self {
            Edited::Saved => json!({ "saved": true, "undo": null }),
            Edited::Changed(i) => json!({ "changed": i.json() }),
            Edited::Gone => json!({ "gone": true }),
            Edited::Bought => json!({ "bought": true }),
            Edited::Bad { name, qty } => {
                let mut bad = json!({});
                for (k, v) in [("name", name), ("qty", qty)] {
                    if let Some(v) = v {
                        bad[k] = json!(v);
                    }
                }
                json!({ "bad": bad })
            }
            Edited::Same { other, after } => json!({ "same": { "id": other.id, "name": other.name, "after": after } }),
        }
    }
}

/// `rev` is the line as the person saw it; None saves over whatever happened since.
pub fn edit(ch: &mut Change, id: i64, rev: Option<i64>, p: &Patch, merge: bool, by: By) -> Out<Edited> {
    let x = ch.x;
    let Some(old) = x.item(id)? else { return Ok(Edited::Gone) };
    if old.on.is_some() {
        return Ok(Edited::Bought);
    }
    if rev.is_some_and(|r| r != old.rev) {
        return Ok(Edited::Changed(old));
    }
    let name = p.name.as_ref().filter(|n| n.is_empty()).map(|_| "error.name_empty");
    let qty = p.qty.as_ref().filter(|q| amount::is_zero(q)).map(|_| "error.qty_zero");
    if name.is_some() || qty.is_some() {
        return Ok(Edited::Bad { name, qty });
    }
    let aisle = match &p.aisle {
        Some(a) if x.aisle_exists(a)? => Some(a.clone()),
        _ => None,
    };
    let mut new = old.clone();
    if let Some(n) = p.name.as_ref().filter(|n| **n != old.name) {
        (new.name, new.key) = (n.clone(), x.key(n));
    }
    new.qty = p.qty.clone().unwrap_or(new.qty);
    new.note = p.note.clone().unwrap_or(new.note);
    new.mark = p.mark.clone().unwrap_or(new.mark);
    let renamed = new.key != old.key;
    if let Some(a) = &aisle {
        new.aisle = a.clone();
    } else if renamed && x.chosen(&old.key)?.is_none() {
        let found = x.place(&new.key, &new.name)?;
        if found != OTHER {
            new.aisle = found;
        }
    }
    let twin = if renamed || new.note != old.note { x.twin(&new.key, &new.note, id)? } else { None };
    let changed = new != old;
    if let Some(other) = twin {
        let Some(after) = sum(&x.e.lang, &other.qty, &new.qty) else { return Ok(Edited::Bad { name: None, qty: Some("error.qty_long") }) };
        if !merge {
            return Ok(Edited::Same { other, after });
        }
        let mut both = Item { sample: false, ..other };
        fuse(x, &mut both, &new)?;
        ch.delete(id)?;
        ch.save(&both)?;
    } else if changed {
        ch.save(&Item { sample: false, ..new.clone() })?;
    }
    if changed {
        ch.know(&new.key, &new.name, false)?;
    }
    if let Some(a) = aisle {
        ch.know(&new.key, &new.name, false)?;
        settle(ch, &new.key, &new.name, &a, by)?;
    }
    // A slip of the pen should not be suggested later.
    if renamed && x.listed_of(&old.key)?.is_empty() && x.bought_of(&old.key)?.is_empty() && x.thing(&old.key)?.is_some_and(|t| t.aisle.is_none() && !t.never) {
        ch.forget_thing(&old.key)?;
    }
    Ok(Edited::Saved)
}

pub fn hide_bought(ch: &mut Change) -> Out<usize> {
    let shown = ch.x.shown_bought()?;
    let n = shown.len();
    for i in shown {
        ch.save(&Item { hidden: true, ..i })?;
    }
    Ok(n)
}

/// For other plugins: what was bought in one month. A line bought again after it went back on the list is another purchase.
pub fn bought_in(x: &Ctx, month: &str) -> Rpc {
    day::read(&format!("{month}-01")).filter(|_| month.len() == 7).ok_or_else(|| user("error.failed"))?;
    let rows = db::all(x.c, "SELECT id, name, bought_on FROM items WHERE state = 'bought' AND sample = 0 AND substr(bought_on, 1, 7) = ?1 ORDER BY bought_at, id", [month], |r| {
        let (id, date) = (r.get::<_, i64>(0)?, r.get::<_, String>(2)?);
        Ok(json!({ "id": format!("{id}:{date}"), "name": r.get::<_, String>(1)?, "date": date }))
    })?;
    Ok(json!({ "month": month, "rows": rows }))
}

/// Removes every record of buying a thing, for good.
pub fn forget(x: &Ctx, key: &str) -> Out<(usize, String)> {
    let name = due::name(x, key).unwrap_or_default();
    let n = x.c.execute("DELETE FROM items WHERE state = 'bought' AND key = ?1", [key])?;
    x.c.execute("DELETE FROM things WHERE key = ?1 AND sample AND NOT EXISTS (SELECT 1 FROM items WHERE items.key = ?1)", [key])?;
    if n > 0 {
        db::bump(x.c)?;
    }
    Ok((n, name))
}

/// Things to buy as they are shown: by aisle, then by name.
pub fn sorted(x: &Ctx) -> Out<Vec<Item>> {
    let at: HashMap<String, usize> = aisles::all(x)?.into_iter().enumerate().map(|(n, a)| (a.id, n)).collect();
    let mut items = x.listed()?;
    items.sort_by_cached_key(|i| (at.get(&i.aisle).copied().unwrap_or(usize::MAX), order(&x.e.lang, &i.name)));
    Ok(items)
}

/// The list as a text to send to a phone. Pasted back in, it reads the same.
pub fn copy(x: &Ctx, items: &[Item]) -> Out<String> {
    let [must, maybe] = x.marks();
    let mut lines = vec![];
    for a in aisles::all(x)? {
        let mut here = items.iter().filter(|i| i.aisle == a.id).peekable();
        if here.peek().is_some() {
            lines.push(format!("[{}]", a.name));
        }
        for i in here {
            let note = if i.note.is_empty() { String::new() } else { format!(" ({})", i.note) };
            let mark = match i.mark.as_str() {
                "must" => format!(" · {must}"),
                "maybe" => format!(" · {maybe}"),
                _ => String::new(),
            };
            lines.push(format!("- {}{note}{mark}", i.said()));
        }
    }
    Ok(lines.join("\n"))
}

fn bought(x: &Ctx) -> Out<Vec<Value>> {
    let times: HashMap<String, i64> =
        db::all(x.c, "SELECT key, count(*) FROM items WHERE state = 'bought' GROUP BY key", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut seen = HashSet::new();
    let rows = x.shown_bought()?.into_iter().filter(|i| seen.insert((i.key.clone(), i.note.clone()))).take(BOUGHT_SHOWN);
    let row = |i: Item| {
        json!({ "id": i.id, "key": i.key, "name": i.name, "qty": i.qty, "note": i.note, "mark": i.mark, "on": i.on.map(|o| o.0),
            "times": times.get(&i.key), "sample": i.sample, "rev": i.rev })
    };
    Ok(rows.map(row).collect())
}

/// Lines in the last aisle that the person did not put there, and lines whose aisle the person never chose.
pub fn unplaced(x: &Ctx) -> Out<(Vec<Item>, Vec<Item>)> {
    let (mut find, mut loose) = (vec![], vec![]);
    for i in sorted(x)? {
        let chosen = x.chosen(&i.key)?;
        if i.aisle == OTHER && chosen.as_deref() != Some(OTHER) {
            find.push(i.clone());
        }
        if chosen.is_none() {
            loose.push(i);
        }
    }
    Ok((find, loose))
}

pub fn state(x: &Ctx) -> Rpc {
    let items = sorted(x)?;
    let (due, any_gap) = due::list(x)?;
    let mut never: Vec<_> = x.things()?.into_iter().filter(|t| t.never).collect();
    never.sort_by_cached_key(|t| order(&x.e.lang, &t.name));
    let (find, loose) = unplaced(x)?;
    let (text, preview) = x.draft()?;
    let preview = match check::Preview::read(x, &preview) {
        Some(mut p) => {
            p.count(x)?;
            p.json()
        }
        None => Value::Null,
    };
    Ok(json!({
        "rev": db::rev(x.c)?, "today": day::write(x.now.today),
        "aisles": aisles::all(x)?.iter().map(|a| json!({ "id": a.id, "name": a.name })).collect::<Vec<_>>(),
        "to_buy": items.iter().map(Item::json).collect::<Vec<_>>(),
        "due": due, "any_gap": any_gap,
        "never": never.iter().map(|t| json!({ "key": t.key, "name": t.name })).collect::<Vec<_>>(),
        "bought": bought(x)?,
        "sample": db::count(x.c, "SELECT count(*) FROM items WHERE sample", [])?,
        "empty": db::count(x.c, "SELECT count(*) FROM items", [])? == 0,
        "find": find.len(), "loose": loose.len(),
        "copy": copy(x, &items)?,
        "draft": { "text": text, "preview": preview },
    }))
}

/// One line to buy with the days it was bought on.
pub fn detail(x: &Ctx, id: i64) -> Rpc {
    let i = x.item(id)?.ok_or_else(|| user("error.gone"))?;
    if i.on.is_some() {
        return Err(user("error.bought"));
    }
    let past = due::history(x, Some(&i.key))?.remove(&i.key);
    let days: Vec<String> = past.iter().flat_map(|b| b.days.iter().rev().take(5)).map(|d| day::write(*d)).collect();
    Ok(json!({ "item": i.json(), "days": days, "gap": past.and_then(|b| b.gap) }))
}

pub fn id(args: &Value) -> Out<i64> {
    args["id"].as_i64().ok_or_else(|| user("error.gone"))
}

/// Every whole number in a list, once each.
pub fn ids(v: &Value) -> Vec<i64> {
    let mut seen = HashSet::new();
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|i| seen.insert(*i)).collect()
}
