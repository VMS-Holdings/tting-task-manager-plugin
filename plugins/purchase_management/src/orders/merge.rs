//! Several requests for a quote to one vendor become one.
use super::lines::{self, Line, MOST_LINES};
use super::{Order, load, refresh, state};
use crate::cx::{Cx, ids_of};
use crate::{calc, dates};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

struct Plan {
    /// The one with the earliest deadline, and the others.
    groups: Vec<(Order, Vec<Order>)>,
    left: Vec<Order>,
}

fn sort_out(cx: &Cx, a: &Value) -> Out<Plan> {
    let mut plan = Plan { groups: vec![], left: vec![] };
    let mut vendors: Vec<Vec<Order>> = vec![];
    for id in ids_of(a, "ids", 100)? {
        let order = load(cx.c, id)?;
        if !order.quote() {
            plan.left.push(order);
        } else if let Some(mine) = vendors.iter_mut().find(|v| v[0].vendor_id == order.vendor_id) {
            mine.push(order);
        } else {
            vendors.push(vec![order]);
        }
    }
    for mut mine in vendors {
        mine.sort_by(|a, b| (&a.deadline, a.id).cmp(&(&b.deadline, b.id)));
        if mine.len() < 2 {
            plan.left.append(&mut mine);
        } else {
            let into = mine.remove(0);
            plan.groups.push((into, mine));
        }
    }
    Ok(plan)
}

fn name(o: &Order) -> Value {
    json!({ "id": o.id, "number": o.number })
}

pub fn plan(cx: &Cx, a: &Value) -> Rpc {
    let plan = sort_out(cx, a)?;
    let mut groups = vec![];
    for (into, gone) in &plan.groups {
        let vendor: Option<String> = db::one(cx.c, "SELECT name FROM vendors WHERE id = ?1", [into.vendor_id], |r| r.get(0))?;
        groups.push(json!({ "vendor": vendor, "into": name(into), "gone": gone.iter().map(name).collect::<Vec<_>>() }));
    }
    Ok(json!({ "groups": groups, "left": plan.left.iter().map(name).collect::<Vec<_>>() }))
}

pub fn merge(cx: &Cx, a: &Value) -> Rpc {
    let plan = sort_out(cx, a)?;
    if plan.groups.is_empty() {
        return Err(user("error.merge_two"));
    }
    for (into, gone) in &plan.groups {
        for from in gone {
            take_in(cx, into, from)?;
        }
        refresh(cx, into.id)?;
    }
    db::bump(cx.c)?;
    let into: Vec<Value> = plan.groups.iter().map(|g| name(&g.0)).collect();
    let gone: Vec<Value> = plan.groups.iter().flat_map(|g| g.1.iter().map(name)).collect();
    Ok(json!({ "into": into, "gone": gone, "left": plan.left.iter().map(name).collect::<Vec<_>>() }))
}

/// The same goods at the same terms, coming within a day of each other.
fn same(a: &Line, b: &Line) -> bool {
    let near = match (dates::parse(&a.arrival), dates::parse(&b.arrival)) {
        (Some(a), Some(b)) => (a - b).num_days().abs() <= 1,
        _ => a.arrival == b.arrival,
    };
    a.item_id.is_some() && (a.item_id, &a.unit, a.discount, a.tax) == (b.item_id, &b.unit, b.discount, b.tax) && near
}

fn take_in(cx: &Cx, into: &Order, from: &Order) -> Out<()> {
    for l in lines::of(cx.c, from.id)? {
        let there = lines::of(cx.c, into.id)?;
        if let Some(t) = there.iter().find(|t| same(t, &l)) {
            let cheap = if l.price < t.price { &l } else { t };
            let qty = calc::add([t.qty, l.qty])?;
            if qty > lines::MOST_QTY {
                return Err(user("error.number"));
            }
            cx.c.execute("UPDATE order_lines SET qty = ?2, (price, own_price) = (SELECT price, own_price FROM order_lines WHERE id = ?3) WHERE id = ?1", params![t.id, qty, cheap.id])?;
            continue;
        }
        if there.len() as i64 >= MOST_LINES {
            return Err(user("error.too_many_lines"));
        }
        cx.c.execute(
            "INSERT INTO order_lines (order_id, kind, pos, item_id, name, code, body, billing, qty, unit, price, own_price, discount, own_discount, tax, arrival, own_arrival)
             SELECT ?1, kind, (SELECT coalesce(max(pos), 0) + 1 FROM order_lines WHERE order_id = ?1), item_id, name, code, body, billing, qty, unit, price, own_price, discount, own_discount, tax, arrival, own_arrival
             FROM order_lines WHERE id = ?2",
            params![into.id, l.id],
        )?;
    }
    for (column, between) in [("vendor_ref", ", "), ("origin", ", "), ("note", "\n")] {
        let text = |id: i64| -> Out<String> { Ok(db::one(cx.c, &format!("SELECT {column} FROM orders WHERE id = ?1"), [id], |r| r.get(0))?.unwrap_or_default()) };
        let (mine, more) = (text(into.id)?, text(from.id)?);
        if !more.is_empty() && !mine.split(between).any(|part| part == more) {
            let both = if mine.is_empty() { more } else { format!("{mine}{between}{more}") };
            cx.c.execute(&format!("UPDATE orders SET {column} = ?2 WHERE id = ?1"), params![into.id, both])?;
        }
    }
    cx.log("order", into.id, "changed", "merged", "", &from.number, "")?;
    state(cx, from, "cancelled", &into.number)?;
    refresh(cx, from.id)
}
