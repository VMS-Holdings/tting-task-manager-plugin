//! Suppliers and their stars.
use crate::books::cx::{Cx, Row, id};
use crate::books::fields::{self, Found, Kind, Spec};
use crate::books::lists::like;
use crate::books::undo;
use crate::num;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};

const SUPPLIER: &Spec = &[
    ("name", Kind::Name(120)),
    ("contact", Kind::Text(80)),
    ("email", Kind::Text(200)),
    ("phone", Kind::Text(60)),
    ("currency", Kind::Currency),
    ("memo", Kind::Text(2000)),
    ("hidden", Kind::Flag),
];

/// How many quote requests went out to `s`, how many it answered with a quote or a no, and its orders and stars.
const NUMBERS: &str = "(SELECT count(*) FROM asked a JOIN quote_requests q ON q.id = a.quote_request_id WHERE a.supplier_id = s.id AND q.state <> 'draft') AS asked,
    (SELECT count(*) FROM asked a JOIN quote_requests q ON q.id = a.quote_request_id WHERE a.supplier_id = s.id AND q.state <> 'draft'
        AND (a.state = 'declined' OR EXISTS (SELECT 1 FROM quotes x WHERE x.asked_id = a.id))) AS answered,
    (SELECT count(*) FROM orders o WHERE o.supplier_id = s.id) AS orders,
    (SELECT count(*) FROM ratings r WHERE r.supplier_id = s.id) AS ratings,
    (SELECT coalesce(sum(stars), 0) FROM ratings r WHERE r.supplier_id = s.id) AS stars";

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let text = s(args, "text");
    let sql = format!(
        "SELECT s.*, {NUMBERS} FROM suppliers s WHERE (?1 = '' OR s.name LIKE ?2 ESCAPE '\\' OR s.contact LIKE ?2 ESCAPE '\\')
        AND (s.hidden = 0 OR ?3) ORDER BY s.hidden, s.name LIMIT 1000"
    );
    let rows: Vec<Value> = cx
        .rows(&sql, (&text, like(&text), args["hidden"] == true))?
        .iter()
        .map(|r| {
            json!({ "id": r.v("id"), "name": r.v("name"), "currency": r.v("currency"), "contact": r.v("contact"),
                "stars": num::stars(r.n("stars"), r.n("ratings")), "ratings": r.v("ratings"), "asked": r.v("asked"), "answered": r.v("answered"),
                "orders": r.v("orders"), "hidden": r.on("hidden"), "sample": r.on("sample") })
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

pub fn get(cx: &Cx, supplier: i64) -> Rpc {
    let found = cx.rows(
        &format!("SELECT s.*, {NUMBERS} FROM suppliers s WHERE s.id = ?1"),
        [supplier],
    )?;
    let row = found.first().ok_or_else(crate::books::cx::gone)?;
    let mut out = Value::Object(fields::view(SUPPLIER, row));
    for key in ["id", "ver", "asked", "answered"] {
        out[key] = row.v(key);
    }
    let ratings = cx.rows("SELECT id, stars, reason, date FROM ratings WHERE supplier_id = ?1 ORDER BY date DESC, id DESC", [supplier])?;
    let orders = cx.rows("SELECT id, number, date, state, total, currency FROM orders WHERE supplier_id = ?1 ORDER BY date DESC, id DESC LIMIT 20", [supplier])?;
    let orders = orders.into_iter().map(|mut r| {
        let total = num::money(r.n("total"), r.s("currency"));
        r.put("total", total);
        r.0
    });
    out["sample"] = json!(row.on("sample"));
    out["used"] = json!(is_used(cx, supplier)?);
    out["stars"] = json!(num::stars(row.n("stars"), row.n("ratings")));
    out["ratings"] = ratings.into_iter().map(|r| r.0).collect();
    out["orders"] = orders.collect();
    Ok(out)
}

fn is_used(cx: &Cx, supplier: i64) -> Out<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM asked WHERE supplier_id = ?1) OR EXISTS (SELECT 1 FROM orders WHERE supplier_id = ?1)";
    Ok(cx.count(sql, [supplier])? > 0)
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let now = match fields::find(cx, "suppliers", args, |_| true)? {
        Found::Stop(v) => return Ok(v),
        Found::New => None,
        Found::Here(row) => Some(row),
    };
    let mut mine = now.clone().unwrap_or_default();
    fields::merge(cx, SUPPLIER, &args["fields"], &mut mine)?;
    if !mine.s("email").is_empty() && !mine.s("email").contains('@') {
        return Err(user("bad.email"));
    }
    if cx.count(
        "SELECT count(*) FROM suppliers WHERE name = ?1 AND id IS NOT ?2",
        (mine.s("name"), mine.o("id")),
    )? > 0
    {
        return Err(user("error.supplier_same"));
    }
    let Some(now) = now else {
        let new = cx.insert("suppliers", &mine)?;
        return get(cx, new);
    };
    if let Some(stop) = fields::conflict(args, &now, fields::differences(cx, SUPPLIER, &now, &mine))
    {
        return Ok(stop);
    }
    cx.set(
        "suppliers",
        now.n("id"),
        Value::Object(mine.without(&["id", "ver"]).0),
    )?;
    get(cx, now.n("id"))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let supplier = id(args, "id")?;
    cx.need("suppliers", supplier)?;
    if is_used(cx, supplier)? {
        return Err(user("error.supplier_used"));
    }
    let parts = [
        ("suppliers", "id", supplier),
        ("ratings", "supplier_id", supplier),
    ];
    undo::delete(
        cx,
        &format!("suppliers/{supplier}"),
        &parts,
        None,
        Value::Null,
    )
}

pub fn rate(cx: &Cx, args: &Value) -> Rpc {
    let supplier = id(args, "id")?;
    cx.need("suppliers", supplier)?;
    let stars = num::read(&args["stars"], 0)
        .filter(|n| (1..=5).contains(n))
        .ok_or_else(|| user("bad.stars"))?;
    let reason = fields::text(cx, "reason", &args["reason"], 500)?;
    if stars <= 2 && reason.is_empty() {
        return Err(user("bad.stars_reason"));
    }
    cx.insert(
        "ratings",
        &Row::of(
            json!({ "supplier_id": supplier, "stars": stars, "reason": reason, "date": cx.day }),
        ),
    )?;
    get(cx, supplier)
}

pub fn unrate(cx: &Cx, args: &Value) -> Rpc {
    let rating = cx.need("ratings", id(args, "rating_id")?)?;
    cx.run("DELETE FROM ratings WHERE id = ?1", [rating.n("id")])?;
    get(cx, rating.n("supplier_id"))
}
