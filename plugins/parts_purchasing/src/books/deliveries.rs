//! What came for an order, line by line, and putting it into the ship's stock.
use crate::books::cx::{Cx, Row, fault, gone, id, list as items, opt_id};
use crate::books::fields::{self, Found, Kind, Spec};
use crate::books::lists::{List, PAGE, flag, list as page};
use crate::books::stock::{self, Move, move_by};
use crate::books::{cases, clock, lines, orders, sums, undo};
use crate::num;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const SPEC: &Spec = &[("date", Kind::MustDay), ("memo", Kind::Text(4000))];
const LINE: &Spec = &[
    ("returned", Kind::MaybeQty),
    ("damaged", Kind::MaybeQty),
    ("to_stock", Kind::Flag),
    ("make_part", Kind::Flag),
    ("stock_qty", Kind::MaybeQty),
    ("memo", Kind::Text(1000)),
];

/// The most orders still to come that are listed.
const DUE: i64 = 200;

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let l = List {
        from: "deliveries d JOIN orders o ON o.id = d.order_id JOIN cases k ON k.id = o.case_id JOIN ships h ON h.id = k.ship_id
            LEFT JOIN suppliers s ON s.id = o.supplier_id"
            .into(),
        more: ", s.name AS supplier, d.no",
        number: "o.number",
        title: "o.title",
        text: "o.number LIKE ?1 ESCAPE '\\' OR o.title LIKE ?1 ESCAPE '\\' OR s.name LIKE ?1 ESCAPE '\\' OR EXISTS (SELECT 1 FROM order_lines l
            WHERE l.order_id = o.id AND (l.name LIKE ?1 ESCAPE '\\' OR l.number LIKE ?1 ESCAPE '\\'))",
        due: "d.date",
        states: &["arrived", "confirmed"],
        // A late order has nothing here to count: it is among those that are due.
        flags: vec![flag("late", "0", false)],
        late: None,
        page: PAGE,
    };
    let late = args["flag"] == "late" || args["flag"] == "delivery_late";
    let mut args = args.clone();
    if late {
        args["flag"] = json!("late");
    }
    let mut out = page(cx, &l, &args)?.done(|v, r| v["no"] = r.v("no"));
    let due = json!({ "ship": args["ship"], "text": args["text"], "flag": if late { "delivery_late" } else { "to_come" }, "sort": "due", "dir": "asc" });
    let due = page(
        cx,
        &List {
            page: DUE,
            ..orders::list_of(cx)?
        },
        &due,
    )?
    .done(|v, r| {
        v["due"] = r.v("due");
        v["delivery_state"] = json!(orders::delivery_state(r));
    });
    out["flags"]["late"] = due["flags"]["delivery_late"].clone();
    out["due"] = due["rows"].clone();
    Ok(out)
}

/// How much of each line a delivery is asked to bring: what was ordered without what the deliveries before it brought.
fn asked(cx: &Cx, order: i64, no: i64) -> Out<HashMap<i64, i64>> {
    let sql = "SELECT l.id, l.qty - l.given_up - (SELECT coalesce(sum(dl.received + dl.returned), 0) FROM delivery_lines dl
        JOIN deliveries d ON d.id = dl.delivery_id WHERE dl.order_line_id = l.id AND d.no < ?2) AS n FROM order_lines l WHERE l.order_id = ?1";
    Ok(cx
        .rows(sql, (order, no))?
        .iter()
        .map(|r| (r.n("id"), r.n("n").max(0)))
        .collect())
}

fn next_no(cx: &Cx, order: i64) -> Out<i64> {
    cx.count(
        "SELECT coalesce(max(no), 0) + 1 FROM deliveries WHERE order_id = ?1",
        [order],
    )
}

fn missing(asked: i64, returned: i64, received: i64) -> i64 {
    (asked - returned - received).max(0)
}

/// What a line of the order is counted against in stock: its part, or one just like it that is there already.
fn part_of(cx: &Cx, line: &Row) -> Out<Option<Row>> {
    match line.o("part_id") {
        Some(p) => cx.row("parts", p),
        None => stock::same(cx, &line.only(&["name", "number", "maker"])),
    }
}

fn is_service(cx: &Cx, order: &Row) -> Out<bool> {
    let request = order
        .o("request_id")
        .map(|r| cx.row("requests", r))
        .transpose()?
        .flatten();
    Ok(request.is_some_and(|r| r.s("class") == "service"))
}

fn same_unit(line: &Row, part: Option<&Row>) -> bool {
    part.is_none_or(|p| p.s("unit").eq_ignore_ascii_case(line.s("unit")))
}

/// A line as it is when everything still asked for came.
fn blank(line: &Row, part: Option<&Row>, asked: i64, service: bool) -> Row {
    let stock = line.o("part_id").is_some() || !service;
    let own = same_unit(line, part).then_some(asked);
    Row::of(
        json!({ "order_line_id": line.v("id"), "asked": asked, "returned": 0, "missing": 0, "received": asked, "damaged": 0, "to_stock": i64::from(stock),
        "make_part": i64::from(stock && line.o("part_id").is_none()), "stock_qty": own, "place_id": null, "memo": "" }),
    )
}

/// Where the part is kept already.
fn usual_place(cx: &Cx, part: Option<&Row>, ship: i64) -> Out<Value> {
    let Some(part) = part else {
        return Ok(Value::Null);
    };
    let found = cx.rows(
        "SELECT place_id FROM stock WHERE part_id = ?1 AND ship_id = ?2",
        (part.n("id"), ship),
    )?;
    Ok(found.first().map_or(Value::Null, |r| r.v("place_id")))
}

/// Everything about one delivery, or about one that is to be written (`id` null).
fn view(cx: &Cx, order: &Row, own: Option<&Row>) -> Rpc {
    let case = cx.need("cases", order.n("case_id"))?;
    let ship = case.n("ship_id");
    let no = own.map_or_else(|| next_no(cx, order.n("id")), |d| Ok(d.n("no")))?;
    let (asked, service) = (asked(cx, order.n("id"), no)?, is_service(cx, order)?);
    let kept = match own {
        Some(d) => cx.rows(
            "SELECT * FROM delivery_lines WHERE delivery_id = ?1",
            [d.n("id")],
        )?,
        None => vec![],
    };
    let confirmed = own.is_some_and(|d| d.s("state") == "confirmed");
    let (mut rows, mut total) = (vec![], vec![]);
    for l in lines::of(cx, &lines::ORDER, order.n("id"))? {
        let part = part_of(cx, &l)?;
        let now = asked.get(&l.n("id")).copied().unwrap_or(0);
        let mut row = match (kept.iter().find(|k| k.o("order_line_id") == l.o("id")), own) {
            (Some(k), _) => k.clone(),
            (None, Some(_)) => {
                let mut row = blank(&l, part.as_ref(), 0, service);
                row.put("asked", now);
                row
            }
            (None, None) => {
                let mut row = blank(&l, part.as_ref(), now, service);
                row.put("place_id", usual_place(cx, part.as_ref(), ship)?);
                row
            }
        };
        if !confirmed {
            row.put("asked", now);
            row.put(
                "missing",
                missing(now, row.n("returned"), row.n("received")),
            );
        }
        let amount = received_amount(&l, order, row.n("received"))?;
        total.push(amount);
        let q = |key: &str| row.o(key).map_or(Value::Null, num::qty);
        rows.push(json!({ "order_line_id": l.v("id"), "part_id": l.v("part_id"), "number": l.v("number"), "name": l.v("name"), "maker": l.v("maker"),
            "gear": l.v("gear"), "unit": l.v("unit"), "part_unit": part.map(|p| p.v("unit")), "asked": q("asked"), "returned": q("returned"),
            "missing": q("missing"), "received": q("received"), "damaged": q("damaged"), "extra": num::qty(extra(&row)), "short": q("missing"),
            "to_stock": row.on("to_stock"), "make_part": row.on("make_part"), "stock_qty": q("stock_qty"), "place_id": row.v("place_id"),
            "memo": row.v("memo"), "price": num::text(num::net_price(l.n("price"), l.o("discount"), l.o("discount_pct")).into(), num::PRICE),
            "amount": num::money(amount, order.s("currency")) }));
    }
    let supplier = order
        .o("supplier_id")
        .map(|s| cx.need("suppliers", s))
        .transpose()?;
    let places = cx.rows(
        "SELECT id, name FROM places WHERE ship_id = ?1 ORDER BY name",
        [ship],
    )?;
    let open = case.d("closed_on").is_none() && orders::is_out(order);
    let (arrived, get) = (open && !confirmed, |key: &str| {
        own.map_or(Value::Null, |d| d.v(key))
    });
    Ok(
        json!({ "id": get("id"), "ver": get("ver"), "no": no, "date": own.map_or(json!(cx.day), |d| d.v("date")),
        "state": own.map_or(json!("arrived"), |d| d.v("state")), "confirmed_on": get("confirmed_on"), "memo": own.map_or(json!(""), |d| d.v("memo")),
        "ship": cx.ship(ship)?, "supplier": supplier.map(|s| json!({ "id": s.v("id"), "name": s.v("name") })),
        "order": { "id": order.v("id"), "number": order.v("number"), "title": order.v("title"), "due": order.v("due"),
            "late_days": orders::late_days(cx, order), "fit": clock::fit(order.d("due"), order.d("eta"), order.d("etd")), "eta": order.v("eta"),
            "etd": order.v("etd"), "port": order.v("port") },
        "currency": order.v("currency"), "total": num::money(sums::add(total)?, order.s("currency")), "case": cases::case(cx, case.n("id"))?,
        "files": match own { Some(d) => lines::files(cx, "delivery", d.n("id"))?, None => json!([]) }, "sample": case.on("sample"),
        "places": places.into_iter().map(|p| Value::Object(p.0)).collect::<Vec<_>>(), "lines": rows,
        "can": { "edit": arrived, "delete": arrived && own.is_some(), "confirm": arrived && own.is_some(), "unconfirm": open && confirmed } }),
    )
}

fn extra(row: &Row) -> i64 {
    (row.n("received") + row.n("returned") - row.n("asked")).max(0)
}

fn received_amount(line: &Row, order: &Row, received: i64) -> Out<i64> {
    let mut l = line.only(&["price", "discount", "discount_pct"]);
    l.put("qty", received);
    sums::line(&l, order.s("currency"))
}

pub fn get(cx: &Cx, args: &Value) -> Rpc {
    match opt_id(args, "id") {
        Some(d) => show(cx, d),
        None => view(cx, &cx.need("orders", id(args, "order_id")?)?, None),
    }
}

fn show(cx: &Cx, delivery: i64) -> Rpc {
    let row = cx.need("deliveries", delivery)?;
    view(cx, &cx.need("orders", row.n("order_id"))?, Some(&row))
}

/// `(returned, missing, received)`: what was received follows from the others unless it was written itself.
fn counted(cx: &Cx, v: &Value, asked: i64) -> Out<(i64, i64, i64)> {
    let returned = fields::qty(cx, "returned", &v["returned"])?.unwrap_or(0);
    let left_out = fields::qty(cx, "missing", &v["missing"])?.unwrap_or(0);
    let given = if v["by"] == "other" {
        None
    } else {
        fields::qty(cx, "received", &v["received"])?
    };
    let over = || user("bad.over_asked");
    match given {
        Some(received) if returned <= asked => {
            Ok((returned, missing(asked, returned, received), received))
        }
        None if returned + left_out <= asked => {
            Ok((returned, left_out, asked - returned - left_out))
        }
        _ => Err(over()),
    }
}

pub fn count(cx: &Cx, args: &Value) -> Rpc {
    let order = cx.need("orders", id(args, "order_id")?)?;
    let no = match opt_id(args, "id") {
        Some(d) => cx.need("deliveries", d)?.n("no"),
        None => next_no(cx, order.n("id"))?,
    };
    let asked = asked(cx, order.n("id"), no)?;
    let own = lines::of(cx, &lines::ORDER, order.n("id"))?;
    let (mut rows, mut total) = (vec![], vec![]);
    for v in items(args, "lines") {
        let line = own
            .iter()
            .find(|l| l.v("id") == v["order_line_id"])
            .ok_or_else(gone)?;
        let asked = asked.get(&line.n("id")).copied().unwrap_or(0);
        rows.push(match counted(cx, v, asked).and_then(|c| Ok((c, received_amount(line, &order, c.2)?))) {
            Ok(((returned, missing, received), amount)) => {
                total.push(amount);
                json!({ "missing": num::qty(missing), "received": num::qty(received), "extra": num::qty((received + returned - asked).max(0)),
                    "short": num::qty(missing), "amount": num::money(amount, order.s("currency")), "error": null })
            }
            Err(e) => json!({ "missing": v["missing"], "received": v["received"], "extra": 0, "short": 0, "amount": null, "error": e.1 }),
        });
    }
    Ok(json!({ "lines": rows, "total": num::money(sums::add(total)?, order.s("currency")) }))
}

fn read_line(cx: &Cx, v: &Value, line: &Row, asked: i64, ship: i64, service: bool) -> Out<Row> {
    let part = part_of(cx, line)?;
    let mut row = blank(line, part.as_ref(), asked, service);
    fields::merge(cx, LINE, v, &mut row)?;
    let (returned, missing, received) = counted(cx, v, asked)?;
    let damaged = row.n("damaged");
    if damaged > received {
        return Err(user("bad.damaged_over"));
    }
    let made = line.o("part_id").is_some() || row.on("make_part");
    row.put("returned", returned);
    row.put("missing", missing);
    row.put("received", received);
    row.put("damaged", damaged);
    row.put("to_stock", i64::from(row.on("to_stock") && made));
    if same_unit(line, part.as_ref()) {
        row.put("stock_qty", received);
    } else if v.get("stock_qty").is_none() {
        row.put("stock_qty", Value::Null);
    }
    row.put("place_id", opt_id(v, "place_id"));
    stock::check_place(cx, row.o("place_id"), ship)?;
    Ok(row)
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let now = match fields::find(cx, "deliveries", args, |r| r.s("state") == "arrived")? {
        Found::Stop(v) => return Ok(v),
        Found::New => None,
        Found::Here(row) => Some(row),
    };
    let order = orders::receiving(
        cx,
        now.as_ref()
            .map_or_else(|| id(args, "order_id"), |d| Ok(d.n("order_id")))?,
    )?;
    if now.is_none() && !order.on("open_left") {
        return Err(user("error.nothing_left"));
    }
    let ship = cx.need("cases", order.n("case_id"))?.n("ship_id");
    let mut mine = now.clone().unwrap_or_default();
    fields::merge(cx, SPEC, &args["fields"], &mut mine)?;
    let no = now
        .as_ref()
        .map_or_else(|| next_no(cx, order.n("id")), |d| Ok(d.n("no")))?;
    let (asked, service) = (asked(cx, order.n("id"), no)?, is_service(cx, &order)?);
    let own = lines::of(cx, &lines::ORDER, order.n("id"))?;
    let old = match &now {
        Some(d) => cx.rows(
            "SELECT * FROM delivery_lines WHERE delivery_id = ?1 ORDER BY id",
            [d.n("id")],
        )?,
        None => vec![],
    };
    let all: Vec<Value>;
    let given = match (args["lines"].as_array(), &now) {
        (Some(given), _) => Some(&given[..]),
        (None, Some(_)) => None,
        // Nothing said about the lines: all of it came.
        (None, None) => {
            all = own
                .iter()
                .map(|l| json!({ "order_line_id": l.v("id") }))
                .collect();
            Some(&all[..])
        }
    };
    let rows = match given {
        None => old.clone(),
        Some(given) => {
            let mut rows: Vec<Row> = vec![];
            for v in given {
                let line = own
                    .iter()
                    .find(|l| l.v("id") == v["order_line_id"])
                    .ok_or_else(gone)?;
                if rows.iter().any(|r| r.o("order_line_id") == line.o("id")) {
                    return Err(user("bad.line_twice"));
                }
                let asked = asked.get(&line.n("id")).copied().unwrap_or(0);
                rows.push(lines::at(
                    cx,
                    line.n("no") as usize,
                    read_line(cx, v, line, asked, ship, service),
                )?);
            }
            rows
        }
    };
    if !rows.iter().any(|r| r.n("received") + r.n("returned") > 0) {
        return Err(user("error.nothing_came"));
    }
    if let Some(now) = &now {
        let mut differ = fields::differences(cx, SPEC, now, &mine);
        differ.extend(fields::differ(
            "lines",
            words(&own, &old),
            words(&own, &rows),
        ));
        if let Some(stop) = fields::conflict(args, now, differ) {
            return Ok(stop);
        }
    }
    let delivery = match &now {
        Some(d) => {
            cx.set(
                "deliveries",
                d.n("id"),
                Value::Object(mine.without(&["id", "ver"]).0),
            )?;
            d.n("id")
        }
        None => {
            mine.put("order_id", order.v("id"));
            mine.put("no", no);
            cx.insert("deliveries", &mine)?
        }
    };
    cx.run(
        "DELETE FROM delivery_lines WHERE delivery_id = ?1",
        [delivery],
    )?;
    for r in rows {
        let mut row = r.without(&["id"]);
        row.put("delivery_id", delivery);
        cx.insert("delivery_lines", &row)?;
    }
    orders::settle(cx, order.n("id"))?;
    show(cx, delivery)
}

/// `Nozzle 4, Gasket 0 (-6)`, for the window that asks which version to keep.
fn words(own: &[Row], rows: &[Row]) -> String {
    let n = |n: i64| num::text(n.into(), num::QTY);
    let one = |l: &Row| {
        let r = rows.iter().find(|r| r.o("order_line_id") == l.o("id"))?;
        let mut out = format!("{} {}", l.s("name"), n(r.n("received")));
        for (key, mark) in [("returned", "-"), ("damaged", "!")] {
            if r.n(key) > 0 {
                out += &format!(" ({mark}{})", n(r.n(key)));
            }
        }
        Some(out + r.s("memo"))
    };
    own.iter().filter_map(one).collect::<Vec<_>>().join(", ")
}

pub fn confirm(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("deliveries", id(args, "id")?)?;
    let delivery = row.n("id");
    if row.s("state") == "confirmed" {
        return show(cx, delivery);
    }
    let order = orders::receiving(cx, row.n("order_id"))?;
    let case = cx.need("cases", order.n("case_id"))?;
    let ship = case.n("ship_id");
    let asked = asked(cx, order.n("id"), row.n("no"))?;
    let own = lines::of(cx, &lines::ORDER, order.n("id"))?;
    let class = order
        .o("request_id")
        .map(|r| cx.row("requests", r))
        .transpose()?
        .flatten()
        .map(|r| r.s("class").to_string())
        .unwrap_or_default();
    for d in cx.rows(
        "SELECT * FROM delivery_lines WHERE delivery_id = ?1 ORDER BY id",
        [delivery],
    )? {
        let line = own
            .iter()
            .find(|l| l.o("id") == d.o("order_line_id"))
            .ok_or_else(gone)?;
        // Another delivery may have changed since this one was written.
        let asked = asked.get(&line.n("id")).copied().unwrap_or(0);
        let short = missing(asked, d.n("returned"), d.n("received"));
        cx.run(
            "UPDATE delivery_lines SET asked = ?2, missing = ?3 WHERE id = ?1",
            (d.n("id"), asked, short),
        )?;
        if !d.on("to_stock") || d.n("received") == 0 {
            continue;
        }
        let part = match part_of(cx, line)? {
            Some(p) => p,
            None if d.on("make_part") => make_part(cx, line, &class, case.on("sample"))?,
            None => continue,
        };
        let qty = if same_unit(line, Some(&part)) {
            d.n("received")
        } else {
            let vars = json!({ "name": line.s("name"), "unit": part.s("unit") });
            d.o("stock_qty")
                .ok_or_else(|| fault("error.unit_qty", vars))?
        };
        if line.o("part_id").is_none() {
            cx.run(
                "UPDATE order_lines SET part_id = ?2 WHERE id = ?1",
                (line.n("id"), part.n("id")),
            )?;
        }
        cx.run(
            "UPDATE delivery_lines SET stock_qty = ?2 WHERE id = ?1",
            (d.n("id"), qty),
        )?;
        if qty > 0 {
            receive(
                cx,
                part.n("id"),
                ship,
                qty,
                "receive",
                row.s("date"),
                order.n("id"),
                d.n("id"),
            )?;
        }
        if let Some(place) = d.o("place_id") {
            stock::ensure(cx, part.n("id"), ship)?;
            cx.run(
                "UPDATE stock SET place_id = ?3 WHERE part_id = ?1 AND ship_id = ?2",
                (part.n("id"), ship, place),
            )?;
        }
    }
    cx.set(
        "deliveries",
        delivery,
        json!({ "state": "confirmed", "confirmed_on": cx.day }),
    )?;
    orders::settle(cx, order.n("id"))?;
    show(cx, delivery)
}

#[allow(clippy::too_many_arguments)]
fn receive(
    cx: &Cx,
    part: i64,
    ship: i64,
    delta: i64,
    kind: &str,
    date: &str,
    order: i64,
    line: i64,
) -> Out<i64> {
    move_by(
        cx,
        &Move {
            part,
            ship,
            delta,
            kind,
            date,
            used_for: "",
            reason: "",
            order: Some(order),
            delivery_line: Some(line),
        },
    )
}

fn make_part(cx: &Cx, line: &Row, class: &str, sample: bool) -> Out<Row> {
    let mut part = line.only(&[
        "number",
        "number_kind",
        "name",
        "spec",
        "maker",
        "gear",
        "model",
        "serial",
        "unit",
        "hazard",
    ]);
    part.put("class", class);
    part.put("sample", i64::from(sample));
    let id = cx.insert("parts", &part)?;
    cx.need("parts", id)
}

pub fn unconfirm(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("deliveries", id(args, "id")?)?;
    let delivery = row.n("id");
    if row.s("state") == "arrived" {
        return show(cx, delivery);
    }
    let order = orders::receiving(cx, row.n("order_id"))?;
    // Moved by an earlier confirmation and taken back since: the sum tells what is still in the stock.
    let sql = "SELECT m.part_id, m.ship_id, m.delivery_line_id, sum(m.delta) AS n, max(s.qty) AS now, max(p.unit) AS unit FROM moves m
        JOIN parts p ON p.id = m.part_id JOIN stock s ON s.part_id = m.part_id AND s.ship_id = m.ship_id
        WHERE m.delivery_line_id IN (SELECT id FROM delivery_lines WHERE delivery_id = ?1) GROUP BY m.part_id, m.ship_id, m.delivery_line_id";
    let moves = cx.rows(sql, [delivery])?;
    let mut all: HashMap<i64, i64> = HashMap::new();
    for m in &moves {
        *all.entry(m.n("part_id")).or_default() += m.n("n");
    }
    for m in &moves {
        let used = all[&m.n("part_id")] - m.n("now");
        if used > 0 {
            return Err(fault(
                "error.already_used",
                json!({ "qty": format!("{} {}", num::text(used.into(), num::QTY), m.s("unit")) }),
            ));
        }
    }
    for m in moves.iter().filter(|m| m.n("n") != 0) {
        receive(
            cx,
            m.n("part_id"),
            m.n("ship_id"),
            -m.n("n"),
            "unreceive",
            &cx.day,
            order.n("id"),
            m.n("delivery_line_id"),
        )?;
    }
    cx.set(
        "deliveries",
        delivery,
        json!({ "state": "arrived", "confirmed_on": null }),
    )?;
    orders::settle(cx, order.n("id"))?;
    show(cx, delivery)
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("deliveries", id(args, "id")?)?;
    let order = orders::receiving(cx, row.n("order_id"))?;
    if row.s("state") != "arrived" {
        return Err(user("error.confirmed"));
    }
    let at = row.n("id");
    // A confirmation taken back leaves its moves in the history, which must not point to nothing.
    cx.run("UPDATE moves SET delivery_line_id = NULL WHERE delivery_line_id IN (SELECT id FROM delivery_lines WHERE delivery_id = ?1)", [at])?;
    let parts = [
        ("deliveries", "id", at),
        ("delivery_lines", "delivery_id", at),
    ];
    let out = undo::delete(
        cx,
        &format!("deliveries/{at}"),
        &parts,
        Some(("delivery", at)),
        json!({ "settle": order.v("id") }),
    )?;
    orders::settle(cx, order.n("id"))?;
    Ok(out)
}
