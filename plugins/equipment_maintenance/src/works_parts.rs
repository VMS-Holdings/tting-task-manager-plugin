//! What a work uses and costs: parts and their way out of the stock, times, other costs, and the sums.
use crate::common::{Cx, PRICE, QTY, amount, choice, day, exact, id, ids, labor, minor, number, number_or_null, prefs, text, units};
use crate::parts::{self, Counts};
use crate::works::{Work, load, there};
use crate::{assets, files, names, story};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const STATES: &[&str] = &["assigned", "reserved", "kitted", "staged", "issued"];

/// A state that holds a part back from other work while it still lies in the stock.
fn holds(state: &str) -> bool {
    matches!(state, "reserved" | "kitted" | "staged")
}

#[derive(Clone, Default)]
struct Line {
    id: i64,
    work: i64,
    part: i64,
    qty: i64,
    state: String,
    own_price: Option<i64>,
    issued: Option<i64>,
    issued_price: Option<i64>,
    name: String,
    unit: String,
    art: String,
    types: String,
    average: Option<i64>,
    gone: bool,
}

impl Line {
    fn price(&self) -> Option<i64> {
        self.own_price.or(self.issued_price).or(self.average)
    }
}

fn lines(x: &Cx, work: Option<i64>, only: Option<i64>) -> Out<Vec<Line>> {
    let sql = "SELECT l.id, l.work_id, l.part_id, l.qty, l.state, l.price, l.issued, l.issued_price, coalesce(p.name, ''), coalesce(p.unit, ''), coalesce(p.art, ''), coalesce(p.types, '[]'),
                 p.price, p.id IS NULL OR p.deleted IS NOT NULL
               FROM work_parts l LEFT JOIN parts p ON p.id = l.part_id WHERE (?1 IS NULL OR l.work_id = ?1) AND (?2 IS NULL OR l.id = ?2) ORDER BY l.id";
    Ok(db::all(x.c, sql, (work, only), |r| {
        Ok(Line {
            id: r.get(0)?,
            work: r.get(1)?,
            part: r.get(2)?,
            qty: r.get(3)?,
            state: r.get(4)?,
            own_price: r.get(5)?,
            issued: r.get(6)?,
            issued_price: r.get(7)?,
            name: r.get(8)?,
            unit: r.get(9)?,
            art: r.get(10)?,
            types: r.get(11)?,
            average: r.get(12)?,
            gone: r.get(13)?,
        })
    })?)
}

/// Parts of a work that is over change only after it is opened again.
fn open_work(x: &Cx, id: i64) -> Out<Work> {
    let w = there(x, id)?;
    if w.is_open() { Ok(w) } else { Err(user("error.work_finished")) }
}

fn touch(x: &Cx, work: i64) -> Out<()> {
    x.c.execute("UPDATE works SET updated = ?2 WHERE id = ?1", (work, x.now))?;
    Ok(())
}

// ---------- parts ----------
fn quantity(v: &Value) -> Out<i64> {
    exact(v, QTY).filter(|n| (1..=1_000_000_000).contains(n)).ok_or_else(|| user("bad.qty"))
}

fn own_price(v: &Value) -> Out<Option<i64>> {
    if v.is_null() { Ok(None) } else { units(v, PRICE).filter(|p| *p >= 0).map(Some).ok_or_else(|| user("bad.price")) }
}

fn add_one(x: &Cx, work: i64, a: &Value) -> Out<i64> {
    let (qty, price) = (quantity(&a["qty"])?, own_price(&a["price"])?);
    let part = a["part"].as_i64().ok_or_else(|| user("bad.part"))?;
    let of_part = db::one(x.c, "SELECT name, unit FROM parts WHERE id = ?1 AND deleted IS NULL", [part], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let (name, unit) = of_part.ok_or_else(|| user("bad.part"))?;
    x.c.execute("INSERT INTO work_parts (work_id, part_id, qty, price) VALUES (?1, ?2, ?3, ?4)", (work, part, qty, price))?;
    story::tell(x, "work", work, "part_added", json!({ "name": name, "qty": number(qty, QTY), "unit": unit }))?;
    join_same(x, work)?;
    let sql = "SELECT id FROM work_parts WHERE work_id = ?1 AND part_id = ?2 AND state = 'assigned' AND price IS ?3";
    Ok(x.c.query_row(sql, (work, part, price), |r| r.get(0))?)
}

pub fn add_all(x: &Cx, work: i64, given: &Value) -> Out<()> {
    given.as_array().into_iter().flatten().try_for_each(|row| add_one(x, work, row).map(|_| ()))
}

/// The parts of another work, none of them held or issued yet.
pub fn copy_all(x: &Cx, from: i64, to: i64) -> Out<()> {
    for l in lines(x, Some(from), None)?.into_iter().filter(|l| !l.gone) {
        x.c.execute("INSERT INTO work_parts (work_id, part_id, qty, price) VALUES (?1, ?2, ?3, ?4)", (to, l.part, l.qty, l.own_price))?;
    }
    join_same(x, to)
}

/// One line for one part, unless the price or the state is another. What was issued keeps its own line with its time and price.
fn join_same(x: &Cx, work: i64) -> Out<()> {
    let sql = "SELECT min(id), sum(qty), part_id, price, state FROM work_parts WHERE work_id = ?1 AND state <> 'issued' GROUP BY part_id, price, state HAVING count(*) > 1";
    type Same = (i64, i64, i64, Option<i64>, String);
    let same: Vec<Same> = db::all(x.c, sql, [work], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
    for (id, qty, part, price, state) in same {
        x.c.execute("UPDATE work_parts SET qty = ?2 WHERE id = ?1", (id, qty))?;
        let sql = "DELETE FROM work_parts WHERE work_id = ?1 AND part_id = ?2 AND price IS ?3 AND state = ?4 AND id <> ?5";
        x.c.execute(sql, (work, part, price, state, id))?;
    }
    Ok(())
}

pub fn part(x: &Cx, a: &Value) -> Rpc {
    let Some(line) = a["id"].as_i64() else {
        let work = open_work(x, id(a, "work")?)?.id;
        touch(x, work)?;
        return add_one(x, work, a).map(|id| json!({ "id": id }));
    };
    let l = lines(x, None, Some(line))?.pop().ok_or_else(|| user("error.gone"))?;
    open_work(x, l.work)?;
    let qty = if a.get("qty").is_some() { quantity(&a["qty"])? } else { l.qty };
    let price = if a.get("price").is_some() { own_price(&a["price"])? } else { l.own_price };
    if qty != l.qty && l.state == "issued" {
        return Err(user("error.part_issued"));
    }
    if holds(&l.state) && a["force"] != true {
        let ask = over(x, &HashMap::from([(l.part, (qty - l.qty, 0))]), &[], l.work)?;
        if !ask.is_empty() {
            return Ok(json!({ "over": ask }));
        }
    }
    x.c.execute("UPDATE work_parts SET qty = ?2, price = ?3 WHERE id = ?1", (l.id, qty, price))?;
    touch(x, l.work)?;
    if qty != l.qty {
        story::tell(x, "work", l.work, "part_changed", json!({ "name": l.name, "from": number(l.qty, QTY), "to": number(qty, QTY), "unit": l.unit }))?;
    }
    if price != l.own_price {
        story::tell(x, "work", l.work, "part_price", json!({ "name": l.name, "from": number_or_null(l.own_price, PRICE), "to": number_or_null(price, PRICE) }))?;
    }
    let sql = "SELECT min(id) FROM work_parts WHERE work_id = ?1 AND part_id = ?2 AND price IS ?3 AND state = ?4 AND (state <> 'issued' OR id = ?5)";
    let id: i64 = x.c.query_row(sql, (l.work, l.part, price, &l.state, l.id), |r| r.get(0))?;
    join_same(x, l.work)?;
    Ok(json!({ "id": id }))
}

pub fn part_remove(x: &Cx, a: &Value) -> Rpc {
    let l = lines(x, None, Some(id(a, "id")?))?.pop().ok_or_else(|| user("error.gone"))?;
    open_work(x, l.work)?;
    if l.state == "issued" && !l.gone {
        parts::change(x, l.part, l.qty, "back", Some(l.work), None, "", x.now)?;
    }
    x.c.execute("DELETE FROM work_parts WHERE id = ?1", [l.id])?;
    touch(x, l.work)?;
    story::tell(x, "work", l.work, "part_removed", json!({ "name": l.name, "qty": number(l.qty, QTY), "unit": l.unit }))?;
    Ok(json!({ "id": l.id }))
}

/// Moves a line to a state. Leaving "issued" brings the part back, entering it takes the part out. Gives the stock when it changed.
fn move_to(x: &Cx, l: &Line, state: &str) -> Out<Option<i64>> {
    if l.state == state {
        return Ok(None);
    }
    let mut stock = None;
    if state == "issued" {
        stock = Some(parts::change(x, l.part, -l.qty, "work", Some(l.work), l.average, "", x.now)?);
        x.c.execute("UPDATE work_parts SET state = 'issued', issued = ?2, issued_price = ?3 WHERE id = ?1", (l.id, x.now, l.average))?;
    } else {
        if l.state == "issued" {
            stock = Some(parts::change(x, l.part, l.qty, "back", Some(l.work), None, "", x.now)?);
        }
        x.c.execute("UPDATE work_parts SET state = ?2, issued = NULL, issued_price = NULL WHERE id = ?1", (l.id, state))?;
    }
    Ok(stock)
}

pub fn part_state(x: &Cx, a: &Value) -> Rpc {
    let w = open_work(x, id(a, "work")?)?;
    let state = choice(a, "state", STATES)?;
    let chosen = ids(&a["ids"]);
    let mut moving = lines(x, Some(w.id), None)?;
    if !a["ids"].is_null() {
        moving.retain(|l| chosen.contains(&l.id));
        if moving.len() != chosen.len() {
            return Err(user("error.gone"));
        }
    }
    moving.retain(|l| !l.gone && l.state != state);
    let mut released = vec![];
    for id in ids(&a["release"]) {
        released.extend(lines(x, None, Some(id))?.into_iter().filter(|l| l.work != w.id && holds(&l.state)));
    }
    if holds(&state) && a["force"] != true {
        let mut by_part: HashMap<i64, (i64, i64)> = HashMap::new();
        for l in moving.iter().filter(|l| !holds(&l.state)) {
            let n = by_part.entry(l.part).or_default();
            n.0 += l.qty;
            n.1 += if l.state == "issued" { l.qty } else { 0 };
        }
        let ask = over(x, &by_part, &released, w.id)?;
        if !ask.is_empty() {
            return Ok(json!({ "over": ask }));
        }
    }
    for l in &released {
        move_to(x, l, "assigned")?;
        join_same(x, l.work)?;
        touch(x, l.work)?;
        story::tell(x, "work", l.work, "part_released", json!({ "name": l.name, "number": w.number }))?;
    }
    for l in &moving {
        move_to(x, l, &state)?;
        story::tell(x, "work", w.id, "part_state", json!({ "name": l.name, "from": l.state, "to": state }))?;
    }
    join_same(x, w.id)?;
    touch(x, w.id)?;
    Ok(json!({ "id": w.id }))
}

/// The parts of which more would be held than there are. `more` has, by part, how much more is held and how much comes back to the stock.
fn over(x: &Cx, more: &HashMap<i64, (i64, i64)>, released: &[Line], work: i64) -> Out<Vec<Value>> {
    let counts = parts::counts(x)?;
    let mut out = vec![];
    for (part, (held, back)) in more.iter().filter(|(_, (held, back))| held > back) {
        let c = counts.get(part).cloned().unwrap_or_default();
        let freed: i64 = released.iter().filter(|l| l.part == *part).map(|l| l.qty).sum();
        let (stock, committed) = (c.stock + back, c.reserved + c.kitted + c.staged + held - freed);
        let too_many = excess(stock, committed);
        if too_many == 0 {
            continue;
        }
        let sql = "SELECT l.id, w.id, w.number, w.title, l.qty FROM work_parts l JOIN works w ON w.id = l.work_id
                   WHERE l.part_id = ?1 AND w.id <> ?2 AND w.deleted IS NULL AND l.state IN ('reserved', 'kitted', 'staged') ORDER BY w.created DESC, l.id";
        let others = db::all(x.c, sql, (part, work), |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "work": r.get::<_, i64>(1)?, "number": r.get::<_, i64>(2)?, "title": r.get::<_, String>(3)?, "qty": number(r.get(4)?, QTY) }))
        })?;
        let name: String = x.c.query_row("SELECT name FROM parts WHERE id = ?1", [part], |r| r.get(0))?;
        out.push(json!({ "part": part, "name": name, "stock": number(stock, QTY), "committed": number(committed, QTY), "over": number(too_many, QTY),
            "ordered": number(c.ordered, QTY), "others": others }));
    }
    out.sort_by_key(|o| o["part"].as_i64());
    Ok(out)
}

/// How much more is held than there is. A stock below zero counts as none.
pub fn excess(stock: i64, committed: i64) -> i64 {
    (committed - stock.max(0)).max(0)
}

/// Takes everything that was not issued yet out of the stock: `[{ part, qty, stock }]`.
pub fn issue_all(x: &Cx, work: i64) -> Out<Vec<Value>> {
    let mut out: Vec<(i64, i64, i64)> = vec![];
    for l in lines(x, Some(work), None)?.iter().filter(|l| !l.gone) {
        let Some(stock) = move_to(x, l, "issued")? else { continue };
        match out.iter_mut().find(|o| o.0 == l.part) {
            Some(o) => (o.1, o.2) = (o.1 + l.qty, stock),
            None => out.push((l.part, l.qty, stock)),
        }
    }
    Ok(out.into_iter().map(|(part, qty, stock)| json!({ "part": part, "qty": number(qty, QTY), "stock": number(stock, QTY) })).collect())
}

/// Lets go of what a cancelled or deleted work holds.
pub fn let_go(x: &Cx, work: i64) -> Out<()> {
    x.c.execute("UPDATE work_parts SET state = 'assigned' WHERE work_id = ?1 AND state <> 'issued'", [work])?;
    join_same(x, work)
}

// ---------- times and costs ----------
/// The work a time or cost belongs to: of the one being changed, or the one named.
fn of_work(x: &Cx, a: &Value, table: &str) -> Out<i64> {
    let work = match a["id"].as_i64() {
        Some(id) => db::one(x.c, &format!("SELECT work_id FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?,
        None => id(a, "work")?,
    };
    load(x, work)?.ok_or_else(|| user("error.gone"))?;
    touch(x, work)?;
    Ok(work)
}

pub fn time(x: &Cx, a: &Value) -> Rpc {
    let work = of_work(x, a, "work_times")?;
    let id = match a["id"].as_i64() {
        Some(id) => id,
        None => {
            let sql = "INSERT INTO work_times (work_id, kind, minutes, rate, day) VALUES (?1, 'work', 0, ?2, ?3) RETURNING id";
            x.c.query_row(sql, (work, prefs(x)?.rate, x.today().to_string()), |r| r.get(0))?
        }
    };
    let is_new = a["id"].is_null();
    let given = |key: &str| a.get(key).is_some();
    if given("kind") {
        x.c.execute("UPDATE work_times SET kind = ?2 WHERE id = ?1", (id, choice(a, "kind", &["inspection", "work", "other"])?))?;
    }
    if given("minutes") || is_new {
        let minutes = a["minutes"].as_i64().filter(|m| (1..=59_940).contains(m)).ok_or_else(|| user("bad.minutes"))?;
        x.c.execute("UPDATE work_times SET minutes = ?2 WHERE id = ?1", (id, minutes))?;
    }
    if given("rate") {
        let rate = own_price(&a["rate"]).map_err(|_| user("bad.rate"))?;
        x.c.execute("UPDATE work_times SET rate = ?2 WHERE id = ?1", (id, rate))?;
    }
    if given("person") {
        x.c.execute("UPDATE work_times SET person_id = ?2 WHERE id = ?1", (id, names::one(x, a, "person", "people")?))?;
    }
    if given("about") {
        x.c.execute("UPDATE work_times SET about = ?2 WHERE id = ?1", (id, text(a, "about", 1000)?))?;
    }
    if !a["day"].is_null() {
        let day = day(&a["day"]).ok_or_else(|| user("bad.day"))?;
        x.c.execute("UPDATE work_times SET day = ?2 WHERE id = ?1", (id, day.to_string()))?;
    }
    tell_time(x, if is_new { "time_added" } else { "time_changed" }, id)?;
    Ok(json!({ "id": id }))
}

fn tell_time(x: &Cx, what: &str, id: i64) -> Out<()> {
    let sql = "SELECT work_id, kind, minutes FROM work_times WHERE id = ?1";
    let (work, kind, minutes): (i64, String, i64) = x.c.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    story::tell(x, "work", work, what, json!({ "kind": kind, "minutes": minutes }))
}

pub fn time_remove(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    of_work(x, a, "work_times")?;
    tell_time(x, "time_removed", id)?;
    x.c.execute("DELETE FROM work_times WHERE id = ?1", [id])?;
    Ok(json!({ "id": id }))
}

pub fn cost(x: &Cx, a: &Value) -> Rpc {
    let work = of_work(x, a, "work_costs")?;
    let is_new = a["id"].is_null();
    let given = |key: &str| a.get(key).is_some();
    let id = match a["id"].as_i64() {
        Some(id) => id,
        None => x.c.query_row("INSERT INTO work_costs (work_id, kind, amount) VALUES (?1, 'other', 0) RETURNING id", [work], |r| r.get(0))?,
    };
    if given("kind") {
        x.c.execute("UPDATE work_costs SET kind = ?2 WHERE id = ?1", (id, choice(a, "kind", &["labor", "travel", "other"])?))?;
    }
    if given("amount") || is_new {
        let amount = units(&a["amount"], minor(&prefs(x)?.currency)).filter(|n| *n > 0).ok_or_else(|| user("bad.amount"))?;
        x.c.execute("UPDATE work_costs SET amount = ?2 WHERE id = ?1", (id, amount))?;
    }
    if given("person") {
        x.c.execute("UPDATE work_costs SET person_id = ?2 WHERE id = ?1", (id, names::one(x, a, "person", "people")?))?;
    }
    if given("about") {
        x.c.execute("UPDATE work_costs SET about = ?2 WHERE id = ?1", (id, text(a, "about", 1000)?))?;
    }
    story::set_files(x, "cost", id, &a["files"])?;
    tell_cost(x, if is_new { "cost_added" } else { "cost_changed" }, id)?;
    Ok(json!({ "id": id }))
}

fn tell_cost(x: &Cx, what: &str, id: i64) -> Out<()> {
    let sql = "SELECT work_id, kind, amount FROM work_costs WHERE id = ?1";
    let (work, kind, amount): (i64, String, i64) = x.c.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    story::tell(x, "work", work, what, json!({ "kind": kind, "amount": number(amount, minor(&prefs(x)?.currency)) }))
}

pub fn cost_remove(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    of_work(x, a, "work_costs")?;
    tell_cost(x, "cost_removed", id)?;
    files::attach(x, "cost", id, &json!([]))?;
    x.c.execute("DELETE FROM work_costs WHERE id = ?1", [id])?;
    Ok(json!({ "id": id }))
}

// ---------- sums ----------
/// In the smallest unit of the currency.
#[derive(Default, Debug, PartialEq)]
pub struct Sums {
    pub parts: i64,
    pub times: i64,
    pub costs: i64,
    pub unpriced: usize,
}

impl Sums {
    pub fn total(&self) -> i64 {
        self.parts + self.times + self.costs
    }
}

/// The parts, times and costs of one work or of all, read at once.
pub struct Lines {
    parts: HashMap<i64, Vec<Line>>,
    /// Minutes and price for an hour.
    times: HashMap<i64, Vec<(i64, Option<i64>)>>,
    costs: HashMap<i64, i64>,
    counts: HashMap<i64, Counts>,
}

impl Lines {
    pub fn load(x: &Cx, work: Option<i64>) -> Out<Self> {
        let mut out = Lines { parts: HashMap::new(), times: HashMap::new(), costs: HashMap::new(), counts: parts::counts(x)? };
        for line in lines(x, work, None)? {
            out.parts.entry(line.work).or_default().push(line);
        }
        let sql = "SELECT work_id, minutes, rate FROM work_times WHERE ?1 IS NULL OR work_id = ?1";
        for (work, minutes, rate) in db::all(x.c, sql, [work], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?)))? {
            out.times.entry(work).or_default().push((minutes, rate));
        }
        let sql = "SELECT work_id, sum(amount) FROM work_costs WHERE ?1 IS NULL OR work_id = ?1 GROUP BY work_id";
        out.costs = db::all(x.c, sql, [work], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        Ok(out)
    }

    fn of(&self, work: i64) -> &[Line] {
        self.parts.get(&work).map_or(&[], Vec::as_slice)
    }

    /// Whether a line can be taken, and whether more of its part is held than there is.
    fn line_ready(&self, l: &Line) -> (bool, bool) {
        let c = self.counts.get(&l.part).cloned().unwrap_or_default();
        let committed = c.reserved + c.kitted + c.staged;
        let needed: i64 = self.of(l.work).iter().filter(|o| o.part == l.part && o.state == "assigned").map(|o| o.qty).sum();
        let ready = match l.state.as_str() {
            "issued" => true,
            _ if l.gone => false,
            "assigned" => c.stock - committed >= needed,
            _ => c.stock >= committed,
        };
        (ready, !l.gone && holds(&l.state) && excess(c.stock, committed) > 0)
    }

    /// `ready` (all, some, no, or none without parts) and `clash` of a work.
    pub fn ready(&self, work: i64) -> (Option<&'static str>, bool) {
        let each: Vec<(bool, bool)> = self.of(work).iter().map(|l| self.line_ready(l)).collect();
        let ready = each.iter().filter(|r| r.0).count();
        let word = if each.is_empty() { None } else { Some(if ready == each.len() { "all" } else if ready > 0 { "some" } else { "no" }) };
        (word, each.iter().any(|r| r.1))
    }

    pub fn sums(&self, work: i64, currency: &str) -> Sums {
        let own = self.of(work);
        Sums {
            parts: own.iter().map(|l| amount(l.qty, l.price().unwrap_or(0), currency)).sum(),
            times: self.times.get(&work).into_iter().flatten().map(|(minutes, rate)| labor(*minutes, rate.unwrap_or(0), currency)).sum(),
            costs: self.costs.get(&work).copied().unwrap_or(0),
            unpriced: own.iter().filter(|l| l.price().is_none()).count(),
        }
    }

    /// `parts`, `times`, `costs` and `sums` of a detail.
    pub fn detail(&self, x: &Cx, work: i64) -> Rpc {
        let currency = prefs(x)?.currency;
        let unit = minor(&currency);
        let types = names::all(x, "part_types")?;
        let part = |l: &Line| {
            let (ready, clash) = self.line_ready(l);
            let kinds: Vec<&str> = crate::common::kept_ids(&l.types).iter().filter_map(|id| types.get(id)).map(String::as_str).collect();
            json!({ "id": l.id, "part": l.part, "name": l.name, "unit": l.unit, "art": assets::art(&l.art, &format!("{}\n{}", l.name, kinds.join("\n"))), "qty": number(l.qty, QTY),
                "state": l.state, "price": number_or_null(l.price(), PRICE), "own_price": number_or_null(l.own_price, PRICE),
                "amount": number(amount(l.qty, l.price().unwrap_or(0), &currency), unit), "ready": ready, "gone": l.gone, "clash": clash, "issued": l.issued })
        };
        let times = db::all(x.c, "SELECT id, kind, minutes, rate, person_id, about, day FROM work_times WHERE work_id = ?1 ORDER BY day, id", [work], |r| {
            let (minutes, rate): (i64, Option<i64>) = (r.get(2)?, r.get(3)?);
            Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "minutes": minutes, "rate": number_or_null(rate, PRICE),
                "amount": number(labor(minutes, rate.unwrap_or(0), &currency), unit), "person": r.get::<_, Option<i64>>(4)?, "about": r.get::<_, String>(5)?, "day": r.get::<_, String>(6)? }))
        })?;
        let mut costs = db::all(x.c, "SELECT id, kind, amount, person_id, about FROM work_costs WHERE work_id = ?1 ORDER BY id", [work], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "amount": number(r.get(2)?, unit), "person": r.get::<_, Option<i64>>(3)?, "about": r.get::<_, String>(4)? }))
        })?;
        for cost in &mut costs {
            cost["files"] = files::of(x, "cost", cost["id"].as_i64().unwrap_or_default())?;
        }
        let sums = self.sums(work, &currency);
        Ok(json!({ "parts": self.of(work).iter().map(part).collect::<Vec<_>>(), "times": times, "costs": costs,
            "sums": { "parts": number(sums.parts, unit), "times": number(sums.times, unit), "costs": number(sums.costs, unit), "total": number(sums.total(), unit), "unpriced": sums.unpriced } }))
    }
}
