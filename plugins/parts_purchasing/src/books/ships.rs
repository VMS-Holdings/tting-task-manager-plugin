//! Ships with their places, the settings, and what every screen starts from.
use crate::books::cx::{Cx, Row, id, opt_id};
use crate::books::fields::{self, Found, Kind, Spec};
use crate::books::{home, sample, undo};
use crate::num;
use plugin_kit::db;
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};

const SHIP: &Spec = &[
    ("name", Kind::Name(40)),
    ("imo", Kind::Text(20)),
    ("memo", Kind::Text(2000)),
    ("hidden", Kind::Flag),
];

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let found = fields::find(cx, "ships", args, |_| true)?;
    let now = match found {
        Found::Stop(v) => return Ok(v),
        Found::New => None,
        Found::Here(row) => Some(row),
    };
    let mut mine = now.clone().unwrap_or_default();
    fields::merge(cx, SHIP, &args["fields"], &mut mine)?;
    let imo = mine.s("imo");
    if !imo.is_empty() && !(imo.len() == 7 && imo.bytes().all(|b| b.is_ascii_digit())) {
        return Err(user("bad.imo"));
    }
    if cx.count(
        "SELECT count(*) FROM ships WHERE name = ?1 AND id IS NOT ?2",
        (mine.s("name"), mine.o("id")),
    )? > 0
    {
        return Err(user("error.ship_same"));
    }
    let Some(now) = now else {
        return Ok(json!({ "id": cx.insert("ships", &mine)? }));
    };
    if let Some(stop) = fields::conflict(args, &now, fields::differences(cx, SHIP, &now, &mine)) {
        return Ok(stop);
    }
    cx.set(
        "ships",
        now.n("id"),
        Value::Object(mine.only(&["name", "imo", "memo", "hidden"]).0),
    )?;
    Ok(json!({ "id": now.v("id") }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let ship = id(args, "id")?;
    cx.need("ships", ship)?;
    let docs = "SELECT (SELECT count(*) FROM requests d JOIN cases k ON k.id = d.case_id WHERE k.ship_id = ?1)
        + (SELECT count(*) FROM quote_requests d JOIN cases k ON k.id = d.case_id WHERE k.ship_id = ?1)
        + (SELECT count(*) FROM orders d JOIN cases k ON k.id = d.case_id WHERE k.ship_id = ?1)";
    if cx.count(docs, [ship])? > 0 {
        return Err(user("error.ship_used"));
    }
    if cx.count("SELECT count(*) FROM moves WHERE ship_id = ?1", [ship])? > 0 {
        return Err(user("error.ship_moves"));
    }
    let parts = [
        ("ships", "id", ship),
        ("places", "ship_id", ship),
        ("stock", "ship_id", ship),
        ("cases", "ship_id", ship),
    ];
    undo::delete(cx, "settings", &parts, None, Value::Null)
}

pub fn save_place(cx: &Cx, args: &Value) -> Rpc {
    let name = fields::text(cx, "place", &args["name"], 60)?;
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    let old = match opt_id(args, "id") {
        Some(id) => Some(cx.need("places", id)?),
        None => None,
    };
    let ship = match &old {
        Some(p) => p.n("ship_id"),
        None => cx.need("ships", id(args, "ship_id")?)?.n("id"),
    };
    let same = "SELECT count(*) FROM places WHERE ship_id = ?1 AND name = ?2 AND id IS NOT ?3";
    if cx.count(same, (ship, &name, old.as_ref().map(|p| p.n("id"))))? > 0 {
        return Err(user("error.place_same"));
    }
    let row = Row::of(json!({ "ship_id": ship, "name": name }));
    let id = match old {
        Some(p) => {
            cx.update("places", p.n("id"), &row)?;
            p.n("id")
        }
        None => cx.insert("places", &row)?,
    };
    Ok(json!({ "id": id }))
}

pub fn delete_place(cx: &Cx, args: &Value) -> Rpc {
    let place = cx.need("places", id(args, "id")?)?;
    let at = place.n("id");
    let ids = |sql: &str| -> Out<Vec<i64>> { Ok(db::all(cx.c, sql, [at], |r| r.get(0))?) };
    let parts = ids("SELECT part_id FROM stock WHERE place_id = ?1")?;
    let lines = ids("SELECT id FROM delivery_lines WHERE place_id = ?1")?;
    let used = parts.len() + lines.len();
    if used > 0 && args["sure"] != true {
        return Ok(json!({ "used": used }));
    }
    let then =
        json!({ "place_id": at, "ship_id": place.v("ship_id"), "parts": parts, "lines": lines });
    undo::delete(cx, "settings", &[("places", "id", at)], None, then)
}

pub fn prefs(cx: &Cx) -> Rpc {
    let text = |key: &str| -> Out<Value> { Ok(json!(cx.pref(key)?.as_str().unwrap_or_default())) };
    Ok(
        json!({ "base": cx.base()?, "limit": cx.pref("limit")?, "approver": text("approver")?, "late_days": cx.answer_days()?,
        "company": text("company")?, "address": text("address")? }),
    )
}

pub fn save_prefs(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["fields"];
    if let Some(v) = f.get("base") {
        let base = fields::currency(cx, "base", v)?;
        if base.is_empty() {
            return Err(user("bad.base"));
        }
        cx.put_pref("base", &json!(base))?;
    }
    let base = cx.base()?;
    // Also read again when only the currency changed, whose amounts may have no decimals.
    let limit = f.get("limit").cloned().unwrap_or(cx.pref("limit")?);
    let limit = fields::number(
        cx,
        "limit",
        &limit,
        num::digits(&base),
        num::MONEY_TOP as i64,
    )?;
    cx.put_pref(
        "limit",
        &limit.map_or(Value::Null, |n| num::money(n, &base)),
    )?;
    for (key, top) in [("approver", 60), ("company", 200), ("address", 500)] {
        if let Some(v) = f.get(key) {
            cx.put_pref(key, &json!(fields::text(cx, key, v, top)?))?;
        }
    }
    if let Some(v) = f.get("late_days") {
        let n = num::read(v, 0)
            .filter(|n| (1..=30).contains(n))
            .ok_or_else(|| user("bad.late_days"))?;
        cx.put_pref("late_days", &json!(n))?;
    }
    prefs(cx)
}

const TABLES: &[&str] = &["request", "quote_request", "order", "delivery"];

pub fn save_columns(cx: &Cx, args: &Value) -> Rpc {
    let table = s(args, "table");
    let wrong = || {
        Fault(
            BAD_PARAMS,
            "columns: [{ key, on }] of request, quote_request, order or delivery".into(),
        )
    };
    let given = args["columns"]
        .as_array()
        .filter(|a| a.len() <= 60 && TABLES.contains(&table.as_str()))
        .ok_or_else(wrong)?;
    let kept: Vec<Value> = given
        .iter()
        .map(|x| {
            let key = x["key"].as_str().filter(|k| k.len() <= 40)?;
            Some(json!({ "key": key, "on": x["on"] == true }))
        })
        .collect::<Option<_>>()
        .ok_or_else(wrong)?;
    cx.put_pref(&format!("columns.{table}"), &json!(kept))?;
    Ok(json!({}))
}

fn ships(cx: &Cx) -> Rpc {
    let places = cx.rows("SELECT id, ship_id, name FROM places ORDER BY name", [])?;
    let ships = cx.rows("SELECT * FROM ships ORDER BY hidden, name", [])?;
    Ok(ships
        .iter()
        .map(|r| {
            let own: Vec<Value> =
                places.iter().filter(|p| p.n("ship_id") == r.n("id")).map(|p| json!({ "id": p.v("id"), "name": p.v("name") })).collect();
            json!({ "id": r.v("id"), "ver": r.v("ver"), "name": r.v("name"), "imo": r.v("imo"), "memo": r.v("memo"), "hidden": r.on("hidden"),
                "sample": r.on("sample"), "places": own })
        })
        .collect())
}

pub fn frame(cx: &Cx, args: &Value) -> Rpc {
    let ship = opt_id(args, "ship");
    let suppliers = cx.rows(
        "SELECT id, name, currency, hidden FROM suppliers ORDER BY hidden, name",
        [],
    )?;
    let suppliers: Vec<Value> = suppliers
        .iter()
        .map(|r| json!({ "id": r.v("id"), "name": r.v("name"), "currency": r.v("currency"), "hidden": r.on("hidden") }))
        .collect();
    let mut columns = json!({});
    for table in TABLES {
        let kept = cx.pref(&format!("columns.{table}"))?;
        if !kept.is_null() {
            columns[*table] = kept;
        }
    }
    let empty = cx.count("SELECT (SELECT count(*) FROM ships) + (SELECT count(*) FROM parts) + (SELECT count(*) FROM suppliers)", [])? == 0;
    let (counts, hot) = home::counts(cx, ship)?;
    let currencies: Vec<Value> = fields::CURRENCIES
        .iter()
        .map(|c| json!({ "code": c, "digits": num::digits(c) }))
        .collect();
    Ok(
        json!({ "rev": db::rev(cx.c)?, "today": cx.day, "ships": ships(cx)?, "suppliers": suppliers, "counts": counts, "hot": hot,
        "sample": sample::documents(cx)?, "empty": empty, "prefs": prefs(cx)?, "currencies": currencies, "units": fields::UNITS,
        "columns": columns }),
    )
}
