use crate::check::{Wrong, int};
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, s, user};
use crate::{customers, db, money};
use rusqlite::params;
use serde_json::{Value, json};

/// Name and size together make one item. The point in a number counts, unlike other marks: 1.5L is not 15L.
pub fn key(name: &str, spec: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    let digit = |n: Option<usize>| n.and_then(|n| c.get(n)).is_some_and(char::is_ascii_digit);
    let name: String = c.iter().enumerate().map(|(n, ch)| if *ch == '.' && digit(n.checked_sub(1)) && digit(Some(n + 1)) { '+' } else { *ch }).collect();
    let spec: String = spec.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    format!("{}\n{spec}", customers::key(&name))
}

pub struct Item {
    pub id: i64,
    pub name: String,
    pub spec: String,
    pub unit: String,
    pub price: Option<i64>,
    pub no_tax: bool,
}

pub fn find(cx: &Cx, id: i64) -> Out<Option<Item>> {
    Ok(db::one(cx.c, "SELECT id, name, spec, unit, price, no_tax FROM items WHERE id = ?1", [id], |r| {
        Ok(Item { id: r.get(0)?, name: r.get(1)?, spec: r.get(2)?, unit: r.get(3)?, price: r.get(4)?, no_tax: r.get(5)? })
    })?)
}

pub fn shown(cx: &Cx) -> Out<Vec<Value>> {
    let sql = "SELECT i.id, i.name, i.spec, i.unit, i.price, i.no_tax, i.hidden, i.sample, u.last, coalesce(u.n, 0) FROM items i
               LEFT JOIN (SELECT l.item_id, max(CASE WHEN s.is_return = 0 THEN s.date END) AS last, count(DISTINCT s.id) AS n
                          FROM sale_lines l JOIN sales s ON s.id = l.sale_id WHERE l.item_id IS NOT NULL GROUP BY l.item_id) u ON u.item_id = i.id
               ORDER BY i.name, i.spec, i.id";
    Ok(db::all(cx.c, sql, [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "spec": r.get::<_, String>(2)?, "unit": r.get::<_, String>(3)?,
            "price": r.get::<_, Option<i64>>(4)?, "no_tax": r.get::<_, bool>(5)?, "hidden": r.get::<_, bool>(6)?, "sample": r.get::<_, bool>(7)?,
            "last_sold": r.get::<_, Option<String>>(8)?, "deals": r.get::<_, i64>(9)? }))
    })?)
}

pub fn with_key(cx: &Cx, name: &str, spec: &str, except: Option<i64>) -> Out<Option<(i64, String)>> {
    let sql = "SELECT id, name FROM items WHERE item_key = ?1 AND id IS NOT ?2";
    Ok(db::one(cx.c, sql, params![key(name, spec), except], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let id = int(&args["id"]);
    let old = match id {
        Some(id) => Some(find(cx, id)?.ok_or_else(|| user("error.gone"))?),
        None => None,
    };
    let has = |field: &str| args.get(field).is_some();
    let text = |field: &str, was: Option<&String>| if has(field) { s(args, field) } else { was.cloned().unwrap_or_default() };
    let (name, spec) = (text("name", old.as_ref().map(|o| &o.name)), text("spec", old.as_ref().map(|o| &o.spec)));
    let mut wrong = Wrong::default();
    if name.is_empty() {
        wrong.say("name", "bad.required");
    }
    wrong.long("name", &name, 80);
    wrong.long("spec", &spec, 60);
    if let Some((_, same)) = with_key(cx, &name, &spec, id)? {
        wrong.add("name", "bad.name_same", json!({ "name": same }));
    }
    let mut put = vec![("item_key", json!(key(&name, &spec))), ("name", json!(name)), ("spec", json!(spec))];
    if has("unit") {
        let unit = s(args, "unit");
        wrong.long("unit", &unit, 10);
        put.push(("unit", json!(unit)));
    }
    if has("price") {
        let price = int(&args["price"]);
        match price {
            None if !args["price"].is_null() => wrong.say("price", "bad.number"),
            Some(n) if n < 0 => wrong.say("price", "bad.number"),
            Some(n) if n > money::TOP * money::PRICE => wrong.say("price", "bad.too_big"),
            _ => {}
        }
        put.push(("price", json!(price)));
    }
    if has("no_tax") {
        put.push(("no_tax", json!(args["no_tax"] == json!(true))));
    }
    if !wrong.none() {
        return wrong.out();
    }
    let id = customers::write(cx, "items", id, &put)?;
    db::bump(cx.c)?;
    Ok(json!({ "id": id }))
}

pub fn hide(cx: &Cx, args: &Value) -> Rpc {
    customers::set_hidden(cx, "items", args)
}

const DEALS: &str = "SELECT count(DISTINCT sale_id) FROM sale_lines WHERE item_id = ?1";

pub fn deals(cx: &Cx, args: &Value) -> Rpc {
    Ok(json!({ "deals": db::count(cx.c, DEALS, [int(&args["id"])])? }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    customers::remove(cx, "items", DEALS, args)
}
