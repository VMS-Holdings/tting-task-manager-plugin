//! Parts and how many of each are on board. A quantity changes only by a move that stays in the history.
use crate::books::cases::OUT_THERE;
use crate::books::cx::{Cx, Row, fault, id, opt_id};
use crate::books::fields::{self, Found, Kind, NUMBER_KINDS, Spec};
use crate::books::lists::{PAGE, like, offset};
use crate::books::{clock, lines, undo};
use crate::num;
use plugin_kit::now_ms;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params_from_iter;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const WEIGHTS: &[&str] = &["normal", "essential", "critical"];
/// The most important first.
pub const BY_WEIGHT: &str =
    "CASE p.weight WHEN 'critical' THEN 0 WHEN 'essential' THEN 1 ELSE 2 END";

const PART: &Spec = &[
    ("name", Kind::Name(512)),
    ("number", Kind::Text(80)),
    ("number_kind", Kind::Code("number_kind", NUMBER_KINDS)),
    ("spec", Kind::Text(500)),
    ("maker", Kind::Text(120)),
    ("gear", Kind::Text(120)),
    ("model", Kind::Text(120)),
    ("serial", Kind::Text(120)),
    ("unit", Kind::Name(10)),
    ("class", Kind::Code("class", fields::CLASSES)),
    ("memo", Kind::Text(2000)),
    ("min", Kind::MaybeQty),
    ("max", Kind::MaybeQty),
    ("lead_days", Kind::Days(3650)),
    ("weight", Kind::Code("weight", WEIGHTS)),
    ("hazard", Kind::Flag),
    ("hidden", Kind::Flag),
];
const ON_SHIP: &Spec = &[
    ("min", Kind::MaybeQty),
    ("max", Kind::MaybeQty),
    ("memo", Kind::Text(1000)),
];

/// What is on the ships in use, each with the limits that count there. `?1` is a ship or null for all.
pub const ON_BOARD: &str = "SELECT s.part_id, s.ship_id, s.qty, coalesce(s.min, p.min) AS min, coalesce(s.max, p.max) AS max, s.place_id,
    s.unit_check, p.hidden = 0 AND coalesce(s.min, p.min, 0) > s.qty AS low
    FROM stock s JOIN parts p ON p.id = s.part_id JOIN ships h ON h.id = s.ship_id WHERE h.hidden = 0 AND (?1 IS NULL OR s.ship_id = ?1)";

fn check_limits(min: Option<i64>, max: Option<i64>) -> Out<()> {
    match (min, max) {
        (Some(min), Some(max)) if min > max => Err(user("bad.min_over_max")),
        _ => Ok(()),
    }
}

fn amount(row: &Row, key: &str) -> Value {
    row.o(key).map_or(Value::Null, num::qty)
}

fn with_unit(qty: i64, unit: &str) -> String {
    format!("{} {unit}", num::text(qty.into(), num::QTY))
}

/// What is on its way to a ship and what was only asked for, of one part.
#[derive(Default, Clone, Copy)]
pub struct Flow {
    pub coming: i64,
    pub asked: i64,
    /// Lines in another unit than the part, which cannot be counted.
    pub unknown: i64,
}

/// What of a request line `rl` went into orders. An order that was replaced counts with what had come. Without `drafts` only what
/// a supplier has.
pub fn ordered_sql(drafts: bool) -> String {
    let draft = if drafts { "l.qty" } else { "0" };
    format!(
        "(SELECT coalesce(sum(CASE WHEN o.state IN {OUT_THERE} THEN l.qty WHEN o.state = 'draft' THEN {draft} WHEN o.state = 'replaced' THEN
            (SELECT coalesce(sum(d.received + d.returned), 0) FROM delivery_lines d WHERE d.order_line_id = l.id) ELSE 0 END), 0)
            FROM order_lines l JOIN orders o ON o.id = l.order_id WHERE l.request_line_id = rl.id)"
    )
}

pub fn flows(cx: &Cx, parts: &[i64], ship: Option<i64>) -> Out<HashMap<(i64, i64), Flow>> {
    let ids = json!(parts).to_string();
    let mut out: HashMap<(i64, i64), Flow> = HashMap::new();
    let coming = format!(
        "SELECT l.part_id, k.ship_id, l.unit = p.unit COLLATE NOCASE AS same, l.qty - l.given_up - (SELECT coalesce(sum(dl.received + dl.returned), 0)
            FROM delivery_lines dl JOIN deliveries d ON d.id = dl.delivery_id WHERE dl.order_line_id = l.id AND d.state = 'confirmed') AS n
        FROM order_lines l JOIN orders o ON o.id = l.order_id JOIN cases k ON k.id = o.case_id JOIN parts p ON p.id = l.part_id
        WHERE l.part_id IN (SELECT value FROM json_each(?1)) AND (?2 IS NULL OR k.ship_id = ?2) AND k.closed_on IS NULL AND o.state IN {OUT_THERE}"
    );
    // What is in a draft order was still only asked for: counted nowhere, it would be asked for again.
    let asked = format!(
        "SELECT rl.part_id, k.ship_id, rl.unit = p.unit COLLATE NOCASE AS same, rl.qty - {} AS n
        FROM request_lines rl JOIN requests r ON r.id = rl.request_id JOIN cases k ON k.id = r.case_id JOIN parts p ON p.id = rl.part_id
        WHERE rl.part_id IN (SELECT value FROM json_each(?1)) AND (?2 IS NULL OR k.ship_id = ?2) AND k.closed_on IS NULL
        AND r.state IN ('waiting', 'approved')",
        ordered_sql(false)
    );
    for (sql, comes) in [(coming, true), (asked, false)] {
        for r in cx.rows(&sql, (&ids, ship))?.iter().filter(|r| r.n("n") > 0) {
            let flow = out.entry((r.n("part_id"), r.n("ship_id"))).or_default();
            match (r.on("same"), comes) {
                (false, _) => flow.unknown += 1,
                (true, true) => flow.coming += r.n("n"),
                (true, false) => flow.asked += r.n("n"),
            }
        }
    }
    Ok(out)
}

/// How much to ask for: up to the most, or to the least when there is no most. Only when it is low.
pub fn fill(qty: i64, min: Option<i64>, max: Option<i64>, flow: Flow) -> i64 {
    let min = min.unwrap_or(0);
    if qty >= min {
        0
    } else {
        (max.unwrap_or(min) - qty - flow.coming - flow.asked).max(0)
    }
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let ship = opt_id(args, "ship");
    let from = format!(
        "WITH b AS ({ON_BOARD}), t AS (SELECT part_id, sum(qty) AS qty, sum(min) AS min, sum(max) AS max, sum(low) AS low_ships,
            max(unit_check) AS unit_check, max(place_id) AS place_id FROM b GROUP BY part_id)
        SELECT {{}} FROM parts p LEFT JOIN t ON t.part_id = p.id LEFT JOIN places pl ON pl.id = t.place_id WHERE "
    );
    let (mut wheres, mut vars) = (
        vec!["1".to_string()],
        vec![ship.map_or(Sql::Null, Sql::Integer)],
    );
    let mut add = |sql: &str, v: Sql| {
        vars.push(v);
        wheres.push(sql.replace('?', &format!("?{}", vars.len())));
    };
    let text = s(args, "text");
    if !text.is_empty() {
        let sql = "(p.name LIKE ? ESCAPE '\\' OR p.number LIKE ? ESCAPE '\\' OR p.spec LIKE ? ESCAPE '\\' OR p.maker LIKE ? ESCAPE '\\')";
        add(sql, Sql::Text(like(&text)));
    }
    add(
        "p.hidden = ?",
        Sql::Integer((args["hidden"] == true).into()),
    );
    for (key, sql) in [("weight", "p.weight = ?"), ("gear", "p.gear = ?")] {
        let v = s(args, key);
        if !v.is_empty() {
            add(sql, Sql::Text(v));
        }
    }
    if let Some(place) = opt_id(args, "place") {
        add(
            "p.id IN (SELECT part_id FROM b WHERE place_id = ?)",
            Sql::Integer(place),
        );
    }
    let wheres = wheres.join(" AND ");
    let all = |what: &str| format!("{}{wheres}", from.replace("{}", what));
    let n = cx
        .rows(
            &all("count(*) AS n, coalesce(sum(t.low_ships > 0), 0) AS low"),
            params_from_iter(vars.clone()),
        )?
        .remove(0);
    let low_only = args["low"] == true;
    let dir = if args["dir"] == "desc" { "DESC" } else { "ASC" };
    let sort = match args["sort"].as_str().unwrap_or("name") {
        "gear" => format!("p.gear = '', p.gear {dir}"),
        "place" => format!("pl.name IS NULL, pl.name {dir}"),
        "qty" => format!("coalesce(t.qty, 0) {dir}"),
        "state" => format!(
            "coalesce(t.low_ships, 0) > 0 {}, {BY_WEIGHT}",
            if dir == "ASC" { "DESC" } else { "ASC" }
        ),
        _ => format!("p.name COLLATE NOCASE {dir}"),
    };
    let what = "p.*, coalesce(t.qty, 0) AS qty, CASE WHEN t.part_id IS NULL THEN p.min ELSE t.min END AS use_min,
        CASE WHEN t.part_id IS NULL THEN p.max ELSE t.max END AS use_max, coalesce(t.low_ships, 0) AS low_ships,
        coalesce(t.unit_check, 0) AS unit_check, t.place_id, pl.name AS place";
    let only = if low_only { " AND t.low_ships > 0" } else { "" };
    let at = offset(args);
    let sql = format!(
        "{}{only} ORDER BY p.hidden, {sort}, p.name COLLATE NOCASE, p.id LIMIT {PAGE} OFFSET {at}",
        all(what)
    );
    let rows = cx.rows(&sql, params_from_iter(vars))?;
    let ids: Vec<i64> = rows.iter().map(|r| r.n("id")).collect();
    let flows = flows(cx, &ids, ship)?;
    let on_ships = if ship.is_none() {
        on_ships(cx, &ids)?
    } else {
        HashMap::new()
    };
    let total = if low_only { n.n("low") } else { n.n("n") };
    let more = at + (rows.len() as i64) < total;
    let place = |r: &Row| {
        r.o("place_id")
            .map_or(Value::Null, |id| json!({ "id": id, "name": r.v("place") }))
    };
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            let of = r.n("id");
            let flow = flows.iter().filter(|(k, _)| k.0 == of).fold(Flow::default(), |a, (_, f)| Flow {
                coming: a.coming + f.coming,
                asked: a.asked + f.asked,
                unknown: a.unknown + f.unknown,
            });
            let ships = on_ships.get(&of).map_or(&[][..], Vec::as_slice);
            let mut out = json!({ "part_id": of, "qty": amount(r, "qty"), "min": amount(r, "use_min"), "max": amount(r, "use_max"),
                "coming": num::qty(flow.coming), "coming_unknown": flow.unknown, "low": r.n("low_ships") > 0, "low_ships": r.v("low_ships"),
                "place": if ship.is_some() || ships.len() == 1 { place(r) } else { Value::Null }, "unit_check": r.on("unit_check"),
                "hazard": r.on("hazard"), "sample": r.on("sample"), "hidden": r.on("hidden"),
                "ships": ships.iter().map(|b| json!({ "ship": { "id": b.v("ship_id"), "name": b.v("ship") }, "qty": amount(b, "qty"),
                    "min": amount(b, "min"), "max": amount(b, "max"), "low": b.on("low"), "place": place(b), "unit_check": b.on("unit_check") })).collect::<Vec<_>>() });
            for key in ["name", "number", "number_kind", "spec", "gear", "unit", "weight"] {
                out[key] = r.v(key);
            }
            out
        })
        .collect();
    let gears = cx.rows(
        "SELECT DISTINCT gear FROM parts WHERE gear <> '' AND hidden = 0 ORDER BY gear LIMIT 200",
        [],
    )?;
    let gears: Vec<Value> = gears.iter().map(|r| r.v("gear")).collect();
    Ok(json!({ "total": total, "low": n.v("low"), "more": more, "gears": gears, "rows": rows }))
}

fn on_ships(cx: &Cx, parts: &[i64]) -> Out<HashMap<i64, Vec<Row>>> {
    let sql = format!(
        "SELECT b.*, h.name AS ship, pl.name AS place FROM ({ON_BOARD} AND s.part_id IN (SELECT value FROM json_each(?2))) b
        JOIN ships h ON h.id = b.ship_id LEFT JOIN places pl ON pl.id = b.place_id ORDER BY h.name"
    );
    let mut out: HashMap<i64, Vec<Row>> = HashMap::new();
    for r in cx.rows(&sql, (None::<i64>, json!(parts).to_string()))? {
        out.entry(r.n("part_id")).or_default().push(r);
    }
    Ok(out)
}

fn is_used(cx: &Cx, part: i64) -> Out<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM moves WHERE part_id = ?1) OR EXISTS (SELECT 1 FROM request_lines WHERE part_id = ?1)
        OR EXISTS (SELECT 1 FROM quote_request_lines WHERE part_id = ?1) OR EXISTS (SELECT 1 FROM order_lines WHERE part_id = ?1)";
    Ok(cx.count(sql, [part])? > 0)
}

pub fn get(cx: &Cx, part: i64) -> Rpc {
    let row = cx.need("parts", part)?;
    let mut out = Value::Object(fields::view(PART, &row));
    let flows = flows(cx, &[part], None)?;
    let sql = "SELECT h.id AS ship_id, h.name, s.part_id, s.ver, s.qty, s.min, s.max, s.place_id, s.memo, s.unit_check FROM ships h
        LEFT JOIN stock s ON s.ship_id = h.id AND s.part_id = ?1 WHERE h.hidden = 0 OR s.qty > 0 ORDER BY h.hidden, h.name";
    let stock: Vec<Value> = cx
        .rows(sql, [part])?
        .iter()
        .map(|b| {
            let (min, max) = (b.o("min").or(row.o("min")), b.o("max").or(row.o("max")));
            let flow = flows.get(&(part, b.n("ship_id"))).copied().unwrap_or_default();
            let low = b.o("part_id").is_some() && !row.on("hidden") && min.unwrap_or(0) > b.n("qty");
            json!({ "ship": { "id": b.v("ship_id"), "name": b.v("name") }, "ver": b.n("ver"), "qty": num::qty(b.n("qty")), "min": amount(b, "min"),
                "max": amount(b, "max"), "use_min": min.map(num::qty), "use_max": max.map(num::qty), "place_id": b.v("place_id"), "memo": b.s("memo"),
                "unit_check": b.on("unit_check"), "low": low, "coming": num::qty(flow.coming), "coming_unknown": flow.unknown,
                "asked": num::qty(flow.asked) })
        })
        .collect();
    for key in ["id", "ver"] {
        out[key] = row.v(key);
    }
    out["sample"] = json!(row.on("sample"));
    out["used"] = json!(is_used(cx, part)?);
    out["stock"] = json!(stock);
    out["files"] = lines::files(cx, "part", part)?;
    Ok(out)
}

/// A part with the same name, number and maker.
pub fn same(cx: &Cx, row: &Row) -> Out<Option<Row>> {
    let sql = "SELECT * FROM parts WHERE name = ?1 COLLATE NOCASE AND number = ?2 COLLATE NOCASE AND maker = ?3 COLLATE NOCASE
        AND id IS NOT ?4 ORDER BY hidden, id LIMIT 1";
    Ok(cx
        .rows(
            sql,
            (row.s("name"), row.s("number"), row.s("maker"), row.o("id")),
        )?
        .pop())
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let now = match fields::find(cx, "parts", args, |_| true)? {
        Found::Stop(v) => return Ok(v),
        Found::New => None,
        Found::Here(row) => Some(row),
    };
    let mut mine = now.clone().unwrap_or_default();
    let f = &args["fields"];
    fields::merge(cx, PART, f, &mut mine)?;
    check_limits(mine.o("min"), mine.o("max"))?;
    if let Some(now) = &now
        && let Some(stop) = fields::conflict(args, now, fields::differences(cx, PART, now, &mine))
    {
        return Ok(stop);
    }
    let named = |r: &Row| ["name", "number", "maker"].map(|k| r.s(k).to_string());
    if args["same_ok"] != true
        && now.as_ref().is_none_or(|n| named(n) != named(&mine))
        && let Some(other) = same(cx, &mine)?
    {
        return Ok(json!({ "same": { "id": other.v("id"), "name": other.v("name") } }));
    }
    let item = fields::text(cx, "from_item", &f["from_item"], 200)?;
    if !item.is_empty() {
        mine.put("from_plugin", "inventory");
        mine.put("from_id", item);
    }
    let part = match now {
        None => cx.insert("parts", &mine)?,
        Some(now) => {
            let part = now.n("id");
            cx.set(
                "parts",
                part,
                Value::Object(mine.clone().without(&["id", "ver"]).0),
            )?;
            if now.s("unit") != mine.s("unit") {
                cx.run(
                    "UPDATE stock SET unit_check = 1, ver = ver + 1 WHERE part_id = ?1",
                    [part],
                )?;
            }
            part
        }
    };
    get(cx, part)
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let part = id(args, "id")?;
    cx.need("parts", part)?;
    if is_used(cx, part)? {
        return Err(user("error.part_used"));
    }
    undo::delete(
        cx,
        &format!("stock/{part}"),
        &[("parts", "id", part), ("stock", "part_id", part)],
        Some(("part", part)),
        Value::Null,
    )
}

fn on_ship(cx: &Cx, part: i64, ship: i64) -> Out<Option<Row>> {
    Ok(cx
        .rows(
            "SELECT * FROM stock WHERE part_id = ?1 AND ship_id = ?2",
            (part, ship),
        )?
        .pop())
}

/// Makes sure the part has a row for the ship.
pub fn ensure(cx: &Cx, part: i64, ship: i64) -> Out<Row> {
    cx.run(
        "INSERT INTO stock (part_id, ship_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
        (part, ship),
    )?;
    on_ship(cx, part, ship)?.ok_or_else(crate::books::cx::gone)
}

/// A place of this ship, or none.
pub fn check_place(cx: &Cx, place: Option<i64>, ship: i64) -> Out<()> {
    match place {
        Some(p)
            if cx.count(
                "SELECT count(*) FROM places WHERE id = ?1 AND ship_id = ?2",
                (p, ship),
            )? == 0 =>
        {
            Err(user("bad.place"))
        }
        _ => Ok(()),
    }
}

pub fn set(cx: &Cx, args: &Value) -> Rpc {
    let (part, ship) = (id(args, "part_id")?, id(args, "ship_id")?);
    if cx.row("parts", part)?.is_none() || cx.row("ships", ship)?.is_none() {
        return Ok(json!({ "gone": true }));
    }
    let now = on_ship(cx, part, ship)?;
    let mut mine = now.clone().unwrap_or_default();
    fields::merge(cx, ON_SHIP, args, &mut mine)?;
    if args.get("place_id").is_some() {
        mine.put("place_id", opt_id(args, "place_id"));
        check_place(cx, mine.o("place_id"), ship)?;
    }
    let of = cx.need("parts", part)?;
    check_limits(mine.o("min").or(of.o("min")), mine.o("max").or(of.o("max")))?;
    if let Some(now) = &now {
        let mut rows = fields::differences(cx, ON_SHIP, now, &mine);
        let name = |r: &Row| -> Out<String> {
            Ok(match r.o("place_id") {
                Some(p) => cx
                    .row("places", p)?
                    .map(|p| p.s("name").to_string())
                    .unwrap_or_default(),
                None => String::new(),
            })
        };
        rows.extend(fields::differ("place_id", name(now)?, name(&mine)?));
        if let Some(stop) = fields::conflict(args, now, rows) {
            return Ok(stop);
        }
    }
    ensure(cx, part, ship)?;
    let sql = "UPDATE stock SET min = ?3, max = ?4, place_id = ?5, memo = ?6, ver = ver + 1 WHERE part_id = ?1 AND ship_id = ?2";
    cx.run(
        sql,
        (
            part,
            ship,
            mine.o("min"),
            mine.o("max"),
            mine.o("place_id"),
            mine.s("memo"),
        ),
    )?;
    get(cx, part)
}

/// One line of the history.
pub struct Move<'a> {
    pub part: i64,
    pub ship: i64,
    pub delta: i64,
    pub kind: &'a str,
    pub date: &'a str,
    pub used_for: &'a str,
    pub reason: &'a str,
    pub order: Option<i64>,
    pub delivery_line: Option<i64>,
}

/// The only way a quantity changes. Never below 0.
pub fn move_by(cx: &Cx, m: &Move) -> Out<i64> {
    let now = ensure(cx, m.part, m.ship)?.n("qty");
    let left = now + m.delta;
    if left < 0 {
        let unit = cx.need("parts", m.part)?;
        return Err(fault(
            "error.stock_short",
            json!({ "qty": with_unit(now, unit.s("unit")) }),
        ));
    }
    if left > num::QTY_TOP {
        return Err(user("bad.stock_top"));
    }
    cx.run(
        "UPDATE stock SET qty = ?3 WHERE part_id = ?1 AND ship_id = ?2",
        (m.part, m.ship, left),
    )?;
    cx.insert(
        "moves",
        &Row::of(json!({ "part_id": m.part, "ship_id": m.ship, "date": m.date, "delta": m.delta, "left_qty": left, "kind": m.kind,
            "used_for": m.used_for, "reason": m.reason, "order_id": m.order, "delivery_line_id": m.delivery_line, "at": now_ms() })),
    )?;
    Ok(left)
}

pub fn use_up(cx: &Cx, args: &Value) -> Rpc {
    let (part, ship) = (id(args, "part_id")?, id(args, "ship_id")?);
    cx.need("parts", part)?;
    cx.need("ships", ship)?;
    let qty = fields::qty(cx, "qty", &args["qty"])?
        .filter(|n| *n > 0)
        .ok_or_else(|| user("bad.qty"))?;
    let date = fields::day(cx, "date", &args["date"])?.unwrap_or_else(|| cx.day.clone());
    let used_for = fields::text(cx, "used_for", &args["used_for"], 200)?;
    let reason = fields::text(cx, "reason", &args["reason"], 500)?;
    move_by(
        cx,
        &Move {
            part,
            ship,
            delta: -qty,
            kind: "use",
            date: &date,
            used_for: &used_for,
            reason: &reason,
            order: None,
            delivery_line: None,
        },
    )?;
    get(cx, part)
}

pub fn count(cx: &Cx, args: &Value) -> Rpc {
    let (part, ship) = (id(args, "part_id")?, id(args, "ship_id")?);
    cx.need("parts", part)?;
    cx.need("ships", ship)?;
    let qty = fields::qty(cx, "qty", &args["qty"])?.ok_or_else(|| user("bad.count"))?;
    let now = on_ship(cx, part, ship)?.map_or(0, |r| r.n("qty"));
    if fields::qty(cx, "qty", &args["seen"])?.is_some_and(|seen| seen != now) {
        return Ok(json!({ "moved": { "qty": num::qty(now) } }));
    }
    let date = fields::day(cx, "date", &args["date"])?.unwrap_or_else(|| cx.day.clone());
    let reason = fields::text(cx, "reason", &args["reason"], 500)?;
    let first = cx.count(
        "SELECT count(*) FROM moves WHERE part_id = ?1 AND ship_id = ?2",
        (part, ship),
    )? == 0;
    let kind = if first { "first" } else { "count" };
    move_by(
        cx,
        &Move {
            part,
            ship,
            delta: qty - now,
            kind,
            date: &date,
            used_for: "",
            reason: &reason,
            order: None,
            delivery_line: None,
        },
    )?;
    cx.run(
        "UPDATE stock SET unit_check = 0 WHERE part_id = ?1 AND ship_id = ?2",
        (part, ship),
    )?;
    get(cx, part)
}

pub fn history(cx: &Cx, args: &Value) -> Rpc {
    let (part, at) = (id(args, "part_id")?, offset(args));
    let sql = format!(
        "SELECT m.*, h.name AS ship, o.number FROM moves m JOIN ships h ON h.id = m.ship_id LEFT JOIN orders o ON o.id = m.order_id
        WHERE m.part_id = ?1 AND (?2 IS NULL OR m.ship_id = ?2) ORDER BY m.date DESC, m.id DESC LIMIT {} OFFSET {at}",
        PAGE + 1
    );
    let mut rows = cx.rows(&sql, (part, opt_id(args, "ship_id")))?;
    let more = rows.len() as i64 > PAGE;
    rows.truncate(PAGE as usize);
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            let order = r.d("number").map(|n| json!({ "id": r.v("order_id"), "number": n }));
            json!({ "id": r.v("id"), "date": r.v("date"), "ship": { "id": r.v("ship_id"), "name": r.v("ship") }, "delta": num::qty(r.n("delta")),
                "left": num::qty(r.n("left_qty")), "kind": r.v("kind"), "used_for": r.v("used_for"), "reason": r.v("reason"), "order": order })
        })
        .collect();
    Ok(json!({ "rows": rows, "more": more }))
}

pub fn needs(cx: &Cx, args: &Value) -> Rpc {
    let ship = id(args, "ship")?;
    let sql = format!(
        "SELECT p.id, p.name, p.number, p.unit, p.weight, b.qty, b.min, b.max FROM ({ON_BOARD}) b JOIN parts p ON p.id = b.part_id
        WHERE b.low ORDER BY {BY_WEIGHT}, CAST(b.qty AS REAL) / b.min, p.name, p.id LIMIT {}",
        lines::TOP
    );
    let rows = cx.rows(&sql, [ship])?;
    let flows = flows(
        cx,
        &rows.iter().map(|r| r.n("id")).collect::<Vec<_>>(),
        Some(ship),
    )?;
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            let flow = flows.get(&(r.n("id"), ship)).copied().unwrap_or_default();
            let fill = fill(r.n("qty"), r.o("min"), r.o("max"), flow);
            json!({ "part_id": r.v("id"), "name": r.v("name"), "number": r.v("number"), "unit": r.v("unit"), "weight": r.v("weight"),
                "qty": amount(r, "qty"), "min": amount(r, "min"), "max": amount(r, "max"), "coming": num::qty(flow.coming),
                "asked": num::qty(flow.asked), "fill": num::qty(fill), "on": fill > 0, "coming_unknown": flow.unknown })
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

/// What the part cost in the last year, the newest first. A line without a part counts when its number and maker are the same.
pub fn paid(
    cx: &Cx,
    part: Option<i64>,
    number: &str,
    maker: &str,
    but: Option<i64>,
) -> Out<Vec<Row>> {
    let sql = format!(
        "SELECT o.id, o.number, o.date, coalesce(s.name, '') AS supplier, o.currency, l.price, l.discount, l.discount_pct, l.qty, l.unit
        FROM order_lines l JOIN orders o ON o.id = l.order_id LEFT JOIN suppliers s ON s.id = o.supplier_id
        WHERE l.id IN (SELECT id FROM order_lines WHERE part_id = ?1 UNION SELECT id FROM order_lines WHERE (part_id IS NULL OR ?1 IS NULL)
            AND ?2 <> '' AND ?3 <> '' AND number = ?2 COLLATE NOCASE AND maker = ?3 COLLATE NOCASE)
        AND o.state IN {OUT_THERE} AND o.date >= ?4 AND o.id IS NOT ?5 ORDER BY o.date DESC, o.id DESC, l.no LIMIT 5"
    );
    let since = clock::year_before(cx.today).to_string();
    let mut rows = cx.rows(&sql, (part, number, maker, since, but))?;
    for r in &mut rows {
        r.put(
            "net",
            num::net_price(r.n("price"), r.o("discount"), r.o("discount_pct")),
        );
    }
    Ok(rows)
}

pub fn prices(cx: &Cx, args: &Value) -> Rpc {
    let part = opt_id(args, "part_id");
    let (mut number, mut maker) = (s(args, "number"), s(args, "maker"));
    if let Some(p) = part.map(|p| cx.need("parts", p)).transpose()? {
        (number, maker) = (p.s("number").into(), p.s("maker").into());
    }
    let rows: Vec<Value> = paid(cx, part, &number, &maker, None)?
        .iter()
        .map(|r| {
            json!({ "order_id": r.v("id"), "order_number": r.v("number"), "date": r.v("date"), "supplier": r.v("supplier"), "currency": r.v("currency"),
                "price": num::text(r.n("net").into(), num::PRICE), "qty": num::qty(r.n("qty")), "unit": r.v("unit") })
        })
        .collect();
    Ok(json!({ "rows": rows }))
}
