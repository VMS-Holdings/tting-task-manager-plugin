//! What a voyage is expected to cost, and what was billed of it.
use crate::model::{self, Cost, crossed, revs_text};
use crate::num::{self, money_text};
use crate::recheck::{self, Touch};
use crate::words;
use crate::world::{self, CostKey, Fleet};
use plugin_kit::db::{all, one};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashMap;

const FIELDS: [&str; 7] = ["ship", "voyage", "kind", "first", "revised", "before", "note"];

/// One invoice on a cost, and what it takes of it in the base currency.
#[derive(Clone, Debug)]
pub struct Part {
    pub id: i64,
    pub number: String,
    pub state: String,
    pub amount: i64,
}

type Billed = HashMap<(bool, CostKey), Vec<Part>>;

pub fn billed(c: &Connection, fleet: &Fleet, base: &str) -> Out<Billed> {
    let mut out: Billed = HashMap::new();
    let sql = "SELECT DISTINCT i.id FROM invoices i JOIN invoice_lines l ON l.invoice_id = i.id WHERE l.kind <> '' AND i.state <> 'rejected' ORDER BY i.id";
    for id in all(c, sql, [], |r| r.get::<_, i64>(0))? {
        let v = model::get(c, id)?;
        for (l, amount) in v.lines.iter().zip(world::base_lines(&v, base)).filter(|(l, _)| !l.kind.is_empty()) {
            let parts = out.entry((v.sample, fleet.cost_key(&v.ship_of(l), &v.voyage_of(l), &l.kind))).or_default();
            let amount = amount.unwrap_or(0);
            match parts.last_mut().filter(|p| p.id == id) {
                Some(p) => p.amount = p.amount.saturating_add(amount),
                None => parts.push(Part { id, number: v.number.clone(), state: v.state.clone(), amount }),
            }
        }
    }
    Ok(out)
}

/// The numbers of one cost.
struct Sums {
    billed: i64,
    left: i64,
}

fn sums(x: &Cost, parts: &[Part]) -> Sums {
    let billed = parts.iter().fold(0i64, |n, p| n.saturating_add(p.amount));
    Sums { billed, left: x.now().saturating_sub(x.before).saturating_sub(billed) }
}

fn row(x: &Cost, parts: &[Part], base: &str) -> Value {
    let money = |n: i64| money_text(n.into(), base);
    let s = sums(x, parts);
    let status = if s.left < 0 { "over" } else if s.billed == 0 && x.before == 0 { "unbilled" } else { "left" };
    let invoice = |p: &Part| json!({ "id": p.id, "number": p.number, "amount": money(p.amount), "state": p.state });
    let locked = |p: &&Part| p.state == "approved";
    json!({ "id": x.id, "rev": x.rev, "ship": x.ship, "voyage": x.voyage, "kind": x.kind, "first": money(x.first), "revised": x.revised.map(money), "now": money(x.now()), "before": money(x.before),
        "billed": money(s.billed), "left": money(s.left), "status": status, "invoices": parts.iter().map(invoice).collect::<Vec<_>>(), "note": x.note, "sample": x.sample,
        "locked_by": parts.iter().filter(locked).map(|p| json!({ "id": p.id, "number": p.number })).collect::<Vec<_>>() })
}

fn parts_of<'a>(b: &'a Billed, fleet: &Fleet, x: &Cost) -> &'a [Part] {
    b.get(&(x.sample, fleet.cost_key(&x.ship, &x.voyage, &x.kind))).map_or(&[], Vec::as_slice)
}

pub fn json(c: &Connection, id: i64) -> Rpc {
    let (fleet, base) = (Fleet::load(c)?, world::limits(c)?.base);
    let x = get(c, id)?;
    Ok(row(&x, parts_of(&billed(c, &fleet, &base)?, &fleet, &x), &base))
}

pub fn get(c: &Connection, id: i64) -> Out<Cost> {
    model::costs(c, None)?.into_iter().find(|x| x.id == id).ok_or_else(|| user("error.not_there"))
}

/// `named`: what a kind is called, so that the search finds it.
pub fn list(c: &Connection, args: &Value, named: impl Fn(&str) -> String) -> Rpc {
    let (fleet, base) = (Fleet::load(c)?, world::limits(c)?.base);
    let billed = billed(c, &fleet, &base)?;
    let (q, only) = (args["q"].as_str().unwrap_or_default().trim().to_lowercase(), args["only"].as_str().unwrap_or_default());
    let mut groups: Vec<((String, String, bool), Vec<Cost>)> = vec![];
    let mut count = 0;
    let own = all(c, "SELECT key, name FROM kinds", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let name = |kind: &str| own.iter().find(|(k, _)| k == kind).map_or_else(|| named(kind), |(_, n)| n.clone());
    for x in model::costs(c, None)? {
        let has = |t: &str| t.to_lowercase().contains(&q);
        let r = row(&x, parts_of(&billed, &fleet, &x), &base);
        if !(q.is_empty() || has(&x.ship) || has(&fleet.shown(&x.ship)) || has(&x.voyage) || has(&x.note) || has(&name(&x.kind))) || (!only.is_empty() && r["status"] != only) {
            continue;
        }
        count += 1;
        let key = (fleet.key(&x.ship), words::voyage_key(&x.voyage), x.sample);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, of)) => of.push(x),
            None => groups.push((key, vec![x])),
        }
    }
    groups.sort_by(|a, b| a.0.0.cmp(&b.0.0).then_with(|| b.0.1.cmp(&a.0.1)));
    let order = |k: &str| model::KINDS.iter().position(|x| *x == k).unwrap_or(usize::MAX);
    let group = |(_, mut of): (_, Vec<Cost>)| {
        of.sort_by_key(|x| (order(&x.kind), x.id));
        let add = |f: &dyn Fn(&Cost) -> i64| money_text(of.iter().map(|x| i128::from(f(x))).sum(), &base);
        json!({ "ship": of[0].ship, "voyage": of[0].voyage, "first": add(&|x| x.first), "now": add(&Cost::now),
            "billed": add(&|x| x.before.saturating_add(sums(x, parts_of(&billed, &fleet, x)).billed)), "left": add(&|x| sums(x, parts_of(&billed, &fleet, x)).left),
            "rows": of.iter().map(|x| row(x, parts_of(&billed, &fleet, x), &base)).collect::<Vec<_>>() })
    };
    Ok(json!({ "base": base, "groups": groups.into_iter().map(group).collect::<Vec<_>>(), "count": count }))
}

fn field(x: &Cost, f: &str, base: &str) -> Value {
    let money = |n: i64| money_text(n.into(), base);
    match f {
        "ship" => json!(x.ship), "voyage" => json!(x.voyage), "kind" => json!(x.kind), "first" => json!(money(x.first)), "revised" => json!(x.revised.map(money)), "before" => json!(money(x.before)), _ => json!(x.note),
    }
}

fn put_fields(c: &Connection, x: &mut Cost, set: &Map<String, Value>, base: &str) -> Out<()> {
    let text = |f: &str| set.get(f).map(|x| x.as_str().map_or_else(|| if x.is_null() { String::new() } else { x.to_string() }, String::from));
    let money = |t: &str| num::typed(t, |s| num::money(s, base));
    if let Some(t) = text("ship") {
        x.ship = words::flat(&t, 120);
    }
    if let Some(t) = text("voyage") {
        x.voyage = words::flat(&t, 60);
    }
    if let Some(t) = text("kind") {
        x.kind = t.trim().into();
    }
    if let Some(t) = text("note") {
        x.note = words::clip(&t, 2000);
    }
    if let Some(t) = text("revised") {
        x.revised = money(&t)?;
    }
    if let Some(t) = text("before") {
        x.before = money(&t)?.unwrap_or(0);
    }
    if let Some(t) = text("first") {
        x.first = money(&t)?.or(x.revised.map(|_| 0)).ok_or_else(|| user("error.amount"))?;
    } else if x.id == 0 && x.revised.is_none() {
        return Err(user("error.amount"));
    }
    if words::ship_keys(&x.ship).is_empty() {
        return Err(user("error.ship"));
    }
    if !crate::invoices::is_kind(c, &x.kind)? {
        return Err(user("error.kind"));
    }
    Ok(())
}

/// The cost there already is for this ship, voyage and kind.
fn twin(c: &Connection, fleet: &Fleet, x: &Cost) -> Out<Option<i64>> {
    let key = fleet.cost_key(&x.ship, &x.voyage, &x.kind);
    Ok(model::costs(c, Some(x.sample))?.into_iter().find(|o| o.id != x.id && fleet.cost_key(&o.ship, &o.voyage, &o.kind) == key).map(|o| o.id))
}

pub fn put(c: &Connection, x: &mut Cost) -> Out<()> {
    let ship = words::ship_keys(&x.ship).into_iter().next().unwrap_or_default();
    if x.id == 0 {
        c.execute("INSERT INTO costs (ship, ship_key, voyage, kind, sample) VALUES (?1, ?2, ?3, ?4, ?5)", params![x.ship, ship, x.voyage, x.kind, x.sample])?;
        x.id = c.last_insert_rowid();
    }
    c.execute(
        "UPDATE costs SET ship = ?2, ship_key = ?3, voyage = ?4, kind = ?5, first = ?6, revised = ?7, before = ?8, note = ?9, revs = ?10, rev = ?11 WHERE id = ?1",
        params![x.id, x.ship, ship, x.voyage, x.kind, x.first, x.revised, x.before, x.note, revs_text(&x.revs), x.rev],
    )?;
    Ok(())
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let base = world::limits(c)?.base;
    let was = match args["id"].as_i64() {
        Some(id) => match model::costs(c, None)?.into_iter().find(|x| x.id == id) {
            Some(x) => x,
            None => return Ok(json!({ "gone": true })),
        },
        None => Cost::default(),
    };
    let empty = Map::new();
    let set = args["set"].as_object().unwrap_or(&empty);
    let mut x = was.clone();
    put_fields(c, &mut x, set, &base)?;
    if let Some(id) = twin(c, &Fleet::load(c)?, &x)? {
        return Ok(json!({ "exists": { "id": id } }));
    }
    let opened = args["rev"].as_i64().unwrap_or(was.rev);
    let changed: Vec<&str> = FIELDS.into_iter().filter(|f| set.contains_key(*f) && field(&was, f, &base) != field(&x, f, &base)).collect();
    let conflict: Vec<Value> = changed.iter().filter(|f| crossed(&was.revs, f, opened)).map(|f| json!({ "field": f, "now": field(&was, f, &base), "mine": field(&x, f, &base) })).collect();
    if !conflict.is_empty() && args["force"] != true {
        return Ok(json!({ "conflict": conflict, "rev": was.rev }));
    }
    x.rev = was.rev + 1;
    for f in changed {
        x.revs.insert(f.into(), x.rev);
    }
    let touch = Touch { costs: args["id"].as_i64().into_iter().collect(), ..Touch::default() };
    let id = recheck::around(c, touch, |c| {
        put(c, &mut x)?;
        Ok((x.id, Touch::cost(x.id)))
    })?;
    Ok(json!({ "cost": json(c, id)? }))
}

/// Adds many at once. One that is there already is left as it is, and counted.
pub fn add_many(c: &Connection, rows: &[Value]) -> Rpc {
    let base = world::limits(c)?.base;
    if rows.len() > 1000 {
        return Err(user("error.too_long"));
    }
    let n = recheck::around(c, Touch::default(), |c| {
        let mut made = vec![];
        for r in rows {
            let mut x = Cost { rev: 1, ..Cost::default() };
            put_fields(c, &mut x, r.as_object().unwrap_or(&Map::new()), &base)?;
            if twin(c, &Fleet::load(c)?, &x)?.is_none() {
                put(c, &mut x)?;
                made.push(x.id);
            }
        }
        Ok((made.len(), Touch { costs: made, ..Touch::default() }))
    })?;
    Ok(json!({ "n": n, "skipped": rows.len() - n }))
}

pub fn deletable(c: &Connection, id: i64) -> Out<Cost> {
    let x = get(c, id)?;
    let (fleet, base) = (Fleet::load(c)?, world::limits(c)?.base);
    let key = fleet.cost_key(&x.ship, &x.voyage, &x.kind);
    if world::billed_on(c, &fleet, &key, x.sample, &base, i64::MAX)?.iter().any(|(v, _)| v.state == "approved") { Err(user("error.approved_attached")) } else { Ok(x) }
}

pub fn delete(c: &Connection, id: i64) -> Rpc {
    deletable(c, id)?;
    recheck::around(c, Touch::cost(id), |c| Ok((c.execute("DELETE FROM costs WHERE id = ?1", [id])?, Touch::default())))?;
    Ok(json!({}))
}

pub fn add_kind(c: &Connection, name: &str) -> Rpc {
    let name = words::flat(name, 40);
    if name.is_empty() {
        return Err(user("error.nothing"));
    }
    if let Some(key) = all(c, "SELECT key, name FROM kinds", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.into_iter().find(|(_, n)| n.to_lowercase() == name.to_lowercase()).map(|(k, _)| k) {
        return Ok(json!({ "key": key, "name": name }));
    }
    let last: i64 = one(c, "SELECT coalesce(max(CAST(substr(key, 5) AS INTEGER)), 0) FROM kinds", [], |r| r.get(0))?.unwrap_or(0);
    let key = format!("own:{}", last + 1);
    c.execute("INSERT INTO kinds (key, name) VALUES (?1, ?2)", [&key, &name])?;
    plugin_kit::db::bump(c)?;
    Ok(json!({ "key": key, "name": name }))
}
