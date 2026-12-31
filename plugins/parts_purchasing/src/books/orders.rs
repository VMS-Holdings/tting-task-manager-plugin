//! Orders, from a draft to what the supplier answered, and what is still to come of each.
use crate::books::cases::{self, LIVE, ORDER, OUT_THERE, QUOTE};
use crate::books::cx::{Cx, Row, fault, id, list as items, opt_id};
use crate::books::fields::{self, DECLINES, Found, Kind, Spec, TERMS};
use crate::books::lists::{List, PAGE, flag, list as page};
use crate::books::quotes::check_decline;
use crate::books::requests::{self, approver, each, own_number, ship_differs, wrong_state};
use crate::books::sums::{self, MONEY, Sum};
use crate::books::{clock, lines, stock, undo};
use crate::num;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const SPEC: &Spec = &[
    ("title", Kind::Text(200)),
    ("date", Kind::MustDay),
    ("due", Kind::Day),
    ("lead_days", Kind::Days(3650)),
    ("payment", Kind::Text(200)),
    ("contact", Kind::Text(80)),
    ("address", Kind::Text(500)),
    ("port", Kind::Text(120)),
    ("eta", Kind::Day),
    ("etd", Kind::Day),
    ("terms", Kind::Code("terms", TERMS)),
    ("terms_place", Kind::Text(200)),
    ("memo", Kind::Text(4000)),
];
const RATE: &Spec = &[("rate", Kind::Rate), ("record_only", Kind::Flag)];
const PROGRESS: &Spec = &[
    ("date", Kind::MustDay),
    (
        "kind",
        Kind::Code(
            "progress",
            &[
                "other",
                "ask",
                "remind",
                "cancel",
                "shipped",
                "ready",
                "on_schedule",
                "logistics_delay",
                "making_delay",
                "partner_delay",
            ],
        ),
    ),
    ("note", Kind::Text(2000)),
    ("shipped_on", Kind::Day),
    ("tracking", Kind::Text(120)),
    ("tracking_url", Kind::Url),
    ("due", Kind::Day),
];

// ---------- approval ----------

/// True for an order `o` that waits for an approval, in SQL.
pub fn needs_approval(cx: &Cx) -> Out<String> {
    let Some(limit) = cx.limit()? else {
        return Ok("0".into());
    };
    let base = cx.base()?;
    // Another base currency than the one of the limit cannot be compared with it.
    let over = if limit == 0 {
        "1".into()
    } else {
        format!("(o.base <> '{base}' OR o.total_base IS NULL OR o.total_base > {limit})")
    };
    Ok(format!(
        "(o.state = 'draft' AND o.record_only = 0 AND o.approved_on IS NULL AND {over})"
    ))
}

/// The same for a total that is no order yet.
pub fn over_limit(cx: &Cx, base: &str, total: Option<i64>) -> Out<bool> {
    let same = cx.base()? == base;
    Ok(cx
        .limit()?
        .is_some_and(|limit| limit == 0 || !same || total.is_none_or(|t| t > limit)))
}

fn waits(cx: &Cx, order: i64) -> Out<bool> {
    Ok(cx.count(
        &format!(
            "SELECT {} FROM orders o WHERE o.id = ?1",
            needs_approval(cx)?
        ),
        [order],
    )? != 0)
}

// ---------- what is still to come ----------

#[derive(Default, Clone, Copy)]
pub struct Left {
    /// Confirmed.
    pub received: i64,
    pub returned: i64,
    /// Not in any delivery yet, counted or not.
    pub to_come: i64,
    done: bool,
}

/// Of every line of an order.
pub fn left(cx: &Cx, order: i64) -> Out<HashMap<i64, Left>> {
    let sql = "SELECT l.id, l.qty - l.given_up AS want,
            coalesce(sum(CASE WHEN d.state = 'confirmed' THEN dl.received END), 0) AS received,
            coalesce(sum(CASE WHEN d.state = 'confirmed' THEN dl.returned END), 0) AS returned, coalesce(sum(dl.received + dl.returned), 0) AS there
        FROM order_lines l LEFT JOIN delivery_lines dl ON dl.order_line_id = l.id LEFT JOIN deliveries d ON d.id = dl.delivery_id
        WHERE l.order_id = ?1 GROUP BY l.id";
    let rows = cx.rows(sql, [order])?;
    Ok(rows
        .iter()
        .map(|r| {
            let (received, returned) = (r.n("received"), r.n("returned"));
            let to_come = (r.n("want") - r.n("there")).max(0);
            (
                r.n("id"),
                Left {
                    received,
                    returned,
                    to_come,
                    done: received + returned >= r.n("want"),
                },
            )
        })
        .collect())
}

/// Writes down what has come, for the lists.
pub fn settle(cx: &Cx, order: i64) -> Out<()> {
    let left = left(cx, order)?;
    let some = left.values().any(|l| l.received + l.returned > 0);
    let arrived = cx.count(
        "SELECT count(*) FROM deliveries WHERE order_id = ?1 AND state = 'arrived'",
        [order],
    )? > 0;
    let got = if some && left.values().all(|l| l.done) {
        "all"
    } else if arrived {
        "arrived"
    } else if some {
        "partly"
    } else {
        ""
    };
    let open = left.is_empty() || left.values().any(|l| l.to_come > 0);
    cx.run(
        "UPDATE orders SET got = ?2, open_left = ?3 WHERE id = ?1",
        (order, got, open),
    )?;
    Ok(())
}

/// Nothing more is expected of the order.
pub fn give_up(cx: &Cx, order: i64) -> Out<()> {
    for (line, l) in left(cx, order)?.iter().filter(|(_, l)| l.to_come > 0) {
        cx.run(
            "UPDATE order_lines SET given_up = given_up + ?2 WHERE id = ?1",
            (line, l.to_come),
        )?;
    }
    settle(cx, order)
}

fn has_deliveries(cx: &Cx, order: i64) -> Out<bool> {
    Ok(cx.count(
        "SELECT count(*) FROM deliveries WHERE order_id = ?1",
        [order],
    )? > 0)
}

pub fn is_out(row: &Row) -> bool {
    matches!(row.s("state"), "sent" | "confirmed" | "changed")
}

pub fn delivery_state(row: &Row) -> &str {
    match (row.s("got"), row.d("due")) {
        ("", None) => "no_date",
        ("", _) => "waiting",
        (got, _) => got,
    }
}

/// How many days late: nothing is when all of it is there.
pub fn late_days(cx: &Cx, row: &Row) -> i64 {
    if is_out(row) && row.on("open_left") {
        clock::late(row.d("due"), cx.today)
    } else {
        0
    }
}

fn answer_late(cx: &Cx, row: &Row) -> Out<i64> {
    let waits = row.s("state") == "sent" && row.s("got").is_empty();
    let days = clock::late(row.d("sent_on"), cx.today);
    Ok(if waits && days >= cx.answer_days()? {
        days
    } else {
        0
    })
}

// ---------- reading ----------

pub fn list_of(cx: &Cx) -> Out<List> {
    let asks = needs_approval(cx)?.replace("o.", "d.");
    let since = clock::plus(cx.today, -cx.answer_days()?);
    let day = &cx.day;
    let out = format!("k.closed_on IS NULL AND d.state IN {OUT_THERE}");
    Ok(List {
        from: "orders d JOIN cases k ON k.id = d.case_id JOIN ships h ON h.id = k.ship_id LEFT JOIN suppliers s ON s.id = d.supplier_id".into(),
        more: ", s.name AS supplier, d.currency, d.total, d.got, d.open_left",
        number: "d.number",
        title: "d.title",
        text: "d.number LIKE ?1 ESCAPE '\\' OR d.title LIKE ?1 ESCAPE '\\' OR s.name LIKE ?1 ESCAPE '\\' OR EXISTS (SELECT 1 FROM order_lines l
            WHERE l.order_id = d.id AND (l.name LIKE ?1 ESCAPE '\\' OR l.number LIKE ?1 ESCAPE '\\'))",
        due: "d.due",
        states: &["draft", "sent", "confirmed", "changed", "declined", "cancelled", "replaced"],
        flags: vec![
            flag("needs_approval", format!("(k.closed_on IS NULL AND {asks})"), true),
            flag("approved", "(d.state = 'draft' AND d.approved_on IS NOT NULL)", true),
            flag("answer_late", format!("(k.closed_on IS NULL AND d.state = 'sent' AND d.got = '' AND d.sent_on <= '{since}')"), true),
            flag("delivery_late", format!("({out} AND d.open_left = 1 AND d.due IS NOT NULL AND d.due < '{day}')"), true),
            flag("record", "d.record_only = 1", true),
            flag("to_send", format!("(k.closed_on IS NULL AND d.state = 'draft' AND NOT {asks})"), false),
            flag("to_come", format!("({out} AND d.open_left = 1)"), false),
        ],
        late: Some(("delivery_late", "due")),
        page: PAGE,
    })
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    Ok(page(cx, &list_of(cx)?, args)?.done(|_, _| {}))
}

fn supplier(cx: &Cx, row: &Row) -> Rpc {
    let found = row
        .o("supplier_id")
        .map(|id| cx.need("suppliers", id))
        .transpose()?;
    Ok(json!(found.map(|s| json!({ "id": s.v("id"), "name": s.v("name"), "contact": s.v("contact"), "currency": s.v("currency") }))))
}

fn numbered(cx: &Cx, table: &str, id: Option<i64>) -> Rpc {
    let found = id.map(|id| cx.row(table, id)).transpose()?.flatten();
    Ok(json!(found.map(
        |r| json!({ "id": r.v("id"), "number": r.v("number") })
    )))
}

fn total(head: &Row, rows: &[Row]) -> Out<Sum> {
    let amounts: Vec<i64> = rows
        .iter()
        .map(|l| sums::line(l, head.s("currency")))
        .collect::<Out<_>>()?;
    sums::sum(head, sums::add(amounts)?)
}

/// What the supplier wants to change, put over the order and its lines. The order itself stays until that is accepted.
fn proposed(row: &Row, rows: &[Row]) -> (Row, Vec<Row>) {
    let answer = row.j("answer");
    let (mut head, mut out) = (row.clone(), rows.to_vec());
    for key in ["freight", "due"] {
        // A day noted after the answer counts, and it is on the order itself.
        if !answer[key].is_null() && !(key == "due" && answer["due_moved"] == true) {
            head.put(key, answer[key].clone());
        }
    }
    for change in items(&answer, "lines") {
        let Some(line) = out.iter_mut().find(|l| l.v("id") == change["id"]) else {
            continue;
        };
        let mut was = line.j("was").as_array().cloned().unwrap_or_default();
        for field in ["qty", "price", "unit", "number", "name"] {
            let new = &change[field];
            if new.is_null() || *new == line.v(field) {
                continue;
            }
            let from = match field {
                "qty" => num::qty(line.n("qty")),
                "price" => json!(num::text(line.n("price").into(), num::PRICE)),
                _ => line.v(field),
            };
            was.retain(|w| w["field"] != field);
            was.push(json!({ "field": field, "from": from, "on": answer["on"] }));
            line.put(field, new.clone());
        }
        line.put("was", json!(was).to_string());
    }
    (head, out)
}

/// Prices far from what was paid before, and another currency than usual.
fn odd(cx: &Cx, row: &Row, rows: &[Row]) -> Out<Vec<Value>> {
    let mut out = vec![];
    let supplier = row
        .o("supplier_id")
        .map(|id| cx.need("suppliers", id))
        .transpose()?
        .unwrap_or_default();
    let (cur, usual) = (row.s("currency"), supplier.s("currency"));
    if !usual.is_empty() && usual != cur {
        out.push(json!({ "key": "odd.currency", "vars": { "currency": cur, "usual": usual } }));
    }
    for l in rows {
        let paid = stock::paid(cx, l.o("part_id"), l.s("number"), l.s("maker"), row.o("id"))?;
        let fair: Vec<i64> = paid
            .iter()
            .filter(|p| p.s("currency") == cur && p.s("unit").eq_ignore_ascii_case(l.s("unit")))
            .map(|p| p.n("net"))
            .collect();
        let price = num::net_price(l.n("price"), l.o("discount"), l.o("discount_pct"));
        if let Some(key) = is_odd(price, &fair) {
            let average = num::div(
                fair.iter().map(|n| i128::from(*n)).sum(),
                fair.len() as i128,
            );
            let vars = json!({ "name": l.s("name"), "price": num::text(price.into(), num::PRICE), "usual": num::text(num::div(average, 100) * 100, num::PRICE),
                "currency": cur });
            out.push(json!({ "key": format!("odd.{key}"), "vars": vars }));
        }
    }
    Ok(out)
}

/// More than one and a half times the average paid, or less than half of it.
pub fn is_odd(price: i64, paid: &[i64]) -> Option<&'static str> {
    let all: i128 = paid.iter().map(|n| i128::from(*n)).sum();
    let twice = i128::from(price) * 2 * paid.len() as i128;
    if all <= 0 {
        None
    } else if twice > 3 * all {
        Some("price_high")
    } else {
        (twice < all).then_some("price_low")
    }
}

pub fn get(cx: &Cx, order: i64) -> Rpc {
    show(cx, order, true)
}

/// The order as it was agreed: without what the supplier only proposed.
pub fn agreed(cx: &Cx, order: i64) -> Rpc {
    show(cx, order, false)
}

fn show(cx: &Cx, order: i64, asked_for: bool) -> Rpc {
    let stored = cx.need("orders", order)?;
    let case = cx.need("cases", stored.n("case_id"))?;
    let kept = lines::of(cx, &lines::ORDER, order)?;
    let (row, rows) = if asked_for && stored.s("state") == "changed" {
        proposed(&stored, &kept)
    } else {
        (stored.clone(), kept)
    };
    let left = left(cx, order)?;
    let sum = total(&row, &rows)?;
    let (state, draft) = (row.s("state"), row.s("state") == "draft");
    let open = case.d("closed_on").is_none();
    let (waits, delivered, out_there) =
        (waits(cx, order)?, has_deliveries(cx, order)?, is_out(&row));
    let mut shown = vec![];
    for l in &rows {
        let mut item = lines::item(l);
        for (k, v) in fields::view(lines::PRICED, l) {
            item[k] = v;
        }
        let of = left.get(&l.n("id")).copied().unwrap_or_default();
        item["amount"] = num::money(sums::line(l, row.s("currency"))?, row.s("currency"));
        item["received"] = num::qty(of.received);
        item["returned"] = num::qty(of.returned);
        item["left"] = num::qty(of.to_come);
        item["was"] = json!(l.j("was").as_array().cloned().unwrap_or_default());
        shown.push(item);
    }
    let answer = row.j("answer");
    let answer = answer["kind"].as_str().map(|k| json!({ "kind": k, "reason": answer["reason"], "note": answer["note"], "due": answer["due"] }));
    let progress = cx.rows("SELECT id, date, kind, note, shipped_on, tracking, tracking_url, due, old_due FROM progress WHERE order_id = ?1 ORDER BY date, id", [order])?;
    let deliveries = cx.rows(
        "SELECT id, no, date, state FROM deliveries WHERE order_id = ?1 ORDER BY no",
        [order],
    )?;
    let replaced_by = cx.rows(
        "SELECT id, number FROM orders WHERE replaces_id = ?1 ORDER BY id DESC LIMIT 1",
        [order],
    )?;
    let objects = |rows: Vec<Row>| -> Value { rows.into_iter().map(|r| r.0).collect() };
    let come = row.on("open_left");

    let mut out = Value::Object(fields::view(SPEC, &row));
    for key in [
        "id",
        "ver",
        "number",
        "state",
        "approved_by",
        "approved_on",
        "sent_on",
        "answered_on",
    ] {
        out[key] = row.v(key);
    }
    out["record_only"] = json!(row.on("record_only"));
    out["needs_approval"] = json!(waits);
    out["supplier"] = supplier(cx, &row)?;
    out["ship"] = cx.ship(case.n("ship_id"))?;
    out["answer_late"] = json!(answer_late(cx, &row)?);
    out["late_days"] = json!(late_days(cx, &row));
    out["delivery_state"] = json!(delivery_state(&row));
    out["fit"] = json!(clock::fit(row.d("due"), row.d("eta"), row.d("etd")));
    out["sum"] = sums::view(&row, &sum, row.s("base"), row.o("rate"), row.d("rate_date"));
    out["answer"] = json!(answer);
    out["replaces"] = numbered(cx, "orders", row.o("replaces_id"))?;
    out["replaced_by"] = json!(replaced_by.into_iter().next().map(|r| r.0));
    out["request"] = numbered(cx, "requests", row.o("request_id"))?;
    out["quote_request"] = numbered(cx, "quote_requests", row.o("quote_request_id"))?;
    out["odd"] = json!(if draft { odd(cx, &row, &rows)? } else { vec![] });
    out["papers"] = lines::papers(cx, &lines::ORDER, order, &rows)?;
    out["sample"] = json!(case.on("sample"));
    out["case"] = cases::case(cx, case.n("id"))?;
    out["files"] = lines::files(cx, "order", order)?;
    out["progress"] = objects(progress);
    out["deliveries"] = objects(deliveries);
    out["lines"] = json!(shown);
    out["can"] = json!({ "edit": open && draft, "delete": open && draft, "approve": open && waits, "send": open && draft && !waits,
        "answer": open && state == "sent", "take": open && state == "changed", "revise": open && out_there && come && row.s("got") != "arrived",
        "cancel": open && out_there && !delivered, "elsewhere": open && state == "declined" && !row.v("quote_request_id").is_null(),
        "deliver": open && out_there && come, "finish": open && out_there && come && delivered, "progress": open && out_there, "copy": true,
        "close": open, "open": !open });
    Ok(out)
}

// ---------- writing ----------

/// A new draft in a case, with its number and total.
pub fn insert(cx: &Cx, case: i64, number: Option<String>, mut row: Row, rows: &[Row]) -> Out<i64> {
    let number = match number {
        Some(n) => {
            // A corrected order carries the number of the first and counts as none of its own.
            if row.o("replaces_id").is_none() {
                cx.run("UPDATE cases SET orders = orders + 1 WHERE id = ?1", [case])?;
            }
            n
        }
        None => cases::number(cx, ORDER, case)?,
    };
    row.put("case_id", case);
    row.put("number", number);
    row.put("sample", cx.need("cases", case)?.v("sample"));
    let order = cx.insert("orders", &row)?;
    lines::write(cx, &lines::ORDER, order, rows)?;
    recount(cx, order)?;
    Ok(order)
}

/// The totals and what is to come, after any change of the lines or the money.
fn recount(cx: &Cx, order: i64) -> Out<()> {
    let row = cx.need("orders", order)?;
    let sum = total(&row, &lines::of(cx, &lines::ORDER, order)?)?;
    let base = row.s("base");
    let rate = sums::rate(row.s("currency"), base, row.o("rate"));
    let in_base = rate.and_then(|r| num::exchange(sum.total, row.s("currency"), r, base));
    cx.run(
        "UPDATE orders SET total = ?2, total_base = ?3 WHERE id = ?1",
        (order, sum.total, in_base),
    )?;
    settle(cx, order)
}

/// The planned day follows the days of delivery, unless it was written itself.
fn plan_due(row: &mut Row, before: Option<&Row>) {
    let Some(days) = row.o("lead_days") else {
        return;
    };
    let moved = before.is_some_and(|b| {
        b.v("due") == row.v("due")
            && (b.v("lead_days") != row.v("lead_days") || b.v("date") != row.v("date"))
    });
    if (moved || row.d("due").is_none())
        && let Some(from) = row.d("date").and_then(clock::day)
    {
        row.put("due", clock::plus(from, days).to_string());
    }
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let now = match fields::find(cx, "orders", args, |r| r.s("state") == "draft")? {
        Found::Stop(v) => return Ok(v),
        Found::New => None,
        Found::Here(row) => Some(row),
    };
    let f = &args["fields"];
    let from = match &now {
        None => opt_id(f, "request_id")
            .map(|r| requests::approved(cx, r))
            .transpose()?,
        Some(_) => None,
    };
    let case = match (&now, &from) {
        (Some(doc), _) | (None, Some(doc)) => Some(cases::open_case(cx, doc)?),
        _ => None,
    };
    let old = now
        .as_ref()
        .map(|r| lines::of(cx, &lines::ORDER, r.n("id")))
        .transpose()?
        .unwrap_or_default();
    let mut mine = now.clone().unwrap_or_default();
    if let Some(r) = &from {
        mine.put("title", r.v("title"));
        mine.put("contact", r.v("requester"));
        mine.put("request_id", r.v("id"));
    }
    if f.get("supplier_id").is_some() || now.is_none() {
        mine.put("supplier_id", opt_id(f, "supplier_id"));
    }
    let supplier = mine
        .o("supplier_id")
        .map(|id| cx.need("suppliers", id))
        .transpose()?;
    fields::merge(cx, MONEY, f, &mut mine)?;
    if now.is_none() {
        mine.put("base", cx.base()?);
    }
    if mine.s("currency").is_empty() {
        let usual = supplier.as_ref().map_or("", |s| s.s("currency"));
        let currency = if usual.is_empty() {
            mine.s("base")
        } else {
            usual
        }
        .to_string();
        // Read again: the amounts have the decimals of the currency.
        let mut f = f.clone();
        f["currency"] = json!(currency);
        fields::merge(cx, MONEY, &f, &mut mine)?;
    }
    fields::merge(cx, SPEC, f, &mut mine)?;
    fields::merge(cx, RATE, f, &mut mine)?;
    plan_due(&mut mine, now.as_ref());
    fields::check_stay(&mine)?;
    if now.as_ref().is_none_or(|n| n.v("rate") != mine.v("rate")) {
        mine.put("rate_date", mine.o("rate").map(|_| cx.day.clone()));
    }
    let own = own_number(cx, ORDER, f, mine.o("id"))?;
    let given = args["lines"].as_array();
    let mut rows = match (given, &from) {
        (Some(given), _) => lines::read(cx, &lines::ORDER, given, &old)?,
        (None, Some(r)) => requests::remaining(cx, r.n("id"))?,
        (None, None) => old.clone(),
    };
    if let (Some(given), Some(r)) = (given, mine.o("request_id")) {
        requests::note_origin(cx, given, &mut rows, r, from.is_some())?;
    }
    if from.is_some() && rows.is_empty() && given.is_none() {
        return Err(user("error.all_ordered"));
    }
    total(&mine, &rows)?;
    let order = match now {
        None => {
            let case = match case {
                Some(c) => c.n("id"),
                None => cases::new(
                    cx,
                    cx.need(
                        "ships",
                        opt_id(f, "ship_id").ok_or_else(|| user("bad.ship"))?,
                    )?
                    .n("id"),
                    false,
                )?,
            };
            insert(cx, case, own, mine, &rows)?
        }
        Some(now) => {
            let case = case.unwrap_or_default();
            if let Some(n) = own {
                mine.put("number", n);
            }
            let ship = opt_id(f, "ship_id").unwrap_or(case.n("ship_id"));
            let name = |r: &Row| -> Out<String> {
                Ok(r.o("supplier_id")
                    .map(|id| cx.row("suppliers", id))
                    .transpose()?
                    .flatten()
                    .map(|s| s.s("name").to_string())
                    .unwrap_or_default())
            };
            let mut money = fields::differences(cx, MONEY, &now, &mine);
            money.extend(fields::differences(cx, &RATE[..1], &now, &mine));
            money.extend(fields::differ("supplier_id", name(&now)?, name(&mine)?));
            money.extend(lines::differ(&lines::ORDER, &old, &rows));
            let other_money = !money.is_empty();
            let mut differ = fields::differences(cx, SPEC, &now, &mine);
            differ.extend(fields::differ(
                "number",
                now.s("number").into(),
                mine.s("number").into(),
            ));
            differ.extend(ship_differs(cx, case.n("ship_id"), ship)?);
            differ.extend(money);
            if let Some(stop) = fields::conflict(args, &now, differ) {
                return Ok(stop);
            }
            cases::move_ship(cx, &case, ship)?;
            if other_money {
                mine.put("approved_by", "");
                mine.put("approved_on", Value::Null);
            }
            let order = now.n("id");
            cx.set(
                "orders",
                order,
                Value::Object(mine.without(&["id", "ver"]).0),
            )?;
            lines::write(cx, &lines::ORDER, order, &rows)?;
            recount(cx, order)?;
            order
        }
    };
    let row = cx.need("orders", order)?;
    if row.on("record_only") && row.o("supplier_id").is_some() && !rows.is_empty() {
        record(cx, &row)?;
    }
    get(cx, order)
}

/// An order that was made before it was written down here: nothing to send or to wait for.
fn record(cx: &Cx, row: &Row) -> Out<()> {
    cx.set(
        "orders",
        row.n("id"),
        json!({ "state": "confirmed", "sent_on": row.v("date"), "answered_on": row.v("date") }),
    )
}

pub fn approve(cx: &Cx, args: &Value) -> Rpc {
    let by = approver(cx, args)?;
    each(cx, args, "orders", |order| {
        let row = cx.need("orders", order)?;
        cases::open_case(cx, &row)?;
        if row.s("state") != "draft" {
            return Err(wrong_state(cx, "order_state", &row));
        }
        if row.d("approved_on").is_none() {
            cx.set(
                "orders",
                order,
                json!({ "approved_by": by, "approved_on": cx.day }),
            )?;
        }
        Ok(())
    })
}

/// Suppliers whose quotes lost: no order that still counts went to them.
fn others(cx: &Cx, row: &Row) -> Out<Vec<Row>> {
    let sql = format!(
        "SELECT a.id AS asked_id, s.name FROM asked a JOIN suppliers s ON s.id = a.supplier_id WHERE a.quote_request_id = ?1 AND a.state = 'quoted'
        AND a.id IS NOT ?2 AND NOT EXISTS (SELECT 1 FROM orders o WHERE o.asked_id = a.id AND o.state IN {LIVE}) ORDER BY a.seq"
    );
    cx.rows(&sql, (row.o("quote_request_id"), row.o("asked_id")))
}

pub fn send_check(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("orders", id(args, "id")?)?;
    let rows = lines::of(cx, &lines::ORDER, row.n("id"))?;
    let others: Vec<Value> = others(cx, &row)?
        .into_iter()
        .map(|r| Value::Object(r.0))
        .collect();
    Ok(
        json!({ "supplier": supplier(cx, &row)?, "lines": rows.len(), "sum": sums::view(&row, &total(&row, &rows)?, row.s("base"), row.o("rate"), row.d("rate_date")),
        "odd": odd(cx, &row, &rows)?, "papers": lines::papers(cx, &lines::ORDER, row.n("id"), &rows)?, "others": others }),
    )
}

pub fn send(cx: &Cx, args: &Value) -> Rpc {
    let order = id(args, "id")?;
    let row = cx.need("orders", order)?;
    if is_out(&row) {
        return get(cx, order);
    }
    cases::open_case(cx, &row)?;
    if row.s("state") != "draft" {
        return Err(wrong_state(cx, "order_state", &row));
    }
    let rows = lines::of(cx, &lines::ORDER, order)?;
    if row.o("supplier_id").is_none() {
        return Err(user("error.no_supplier"));
    }
    if rows.is_empty() {
        return Err(user("error.no_lines"));
    }
    if row.on("record_only") {
        record(cx, &row)?;
        return get(cx, order);
    }
    if waits(cx, order)? {
        return Err(user("error.needs_approval"));
    }
    if lines::papers(cx, &lines::ORDER, order, &rows)?["block"] == true {
        return Err(user("error.papers"));
    }
    let on = fields::day(cx, "sent_on", &args["on"])?.unwrap_or_else(|| cx.day.clone());
    cx.set("orders", order, json!({ "state": "sent", "sent_on": on }))?;
    if let Some(q) = row.o("quote_request_id") {
        if args["decline_others"] != false {
            for a in others(cx, &row)? {
                cx.run(
                    "UPDATE asked SET state = 'lost', state_on = ?2 WHERE id = ?1",
                    (a.n("asked_id"), &cx.day),
                )?;
            }
        }
        if cx.need("quote_requests", q)?.s("state") == "sent" {
            cx.set("quote_requests", q, json!({ "state": "done" }))?;
        }
    }
    get(cx, order)
}

/// An order in a case that is still open, in one of these states.
fn in_state(cx: &Cx, args: &Value, may: impl Fn(&str) -> bool) -> Out<Row> {
    let row = cx.need("orders", id(args, "id")?)?;
    cases::open_case(cx, &row)?;
    if may(row.s("state")) {
        Ok(row)
    } else {
        Err(wrong_state(cx, "order_state", &row))
    }
}

pub fn answer(cx: &Cx, args: &Value) -> Rpc {
    let row = in_state(cx, args, |s| matches!(s, "sent" | "changed"))?;
    let order = row.n("id");
    let on = fields::day(cx, "answered_on", &args["on"])?.unwrap_or_else(|| cx.day.clone());
    let note = fields::text(cx, "note", &args["note"], 2000)?;
    let due = fields::day(cx, "due", &args["due"])?;
    let mut kind = s(args, "kind");
    let mut kept = json!({ "note": note, "due": due, "on": on, "reason": "" });
    if kind == "change" {
        let changes = read_changes(cx, args, &row)?;
        if changes.is_empty() && kept["due"].is_null() && args["freight"].is_null() {
            return Err(user("error.nothing_changed"));
        }
        kept["lines"] = json!(changes);
        kept["freight"] = json!(fields::number(
            cx,
            "freight",
            &args["freight"],
            num::digits(row.s("currency")),
            num::MONEY_TOP as i64
        )?);
        let mut next = row.clone();
        next.put("answer", kept.to_string());
        let rows = lines::of(cx, &lines::ORDER, order)?;
        let (head, rows) = proposed(&next, &rows);
        total(&head, &rows)?;
        // Sent back with nothing different: that is a yes.
        if rows
            .iter()
            .zip(lines::of(cx, &lines::ORDER, order)?)
            .all(|(a, b)| a.only(CHANGED) == b.only(CHANGED))
            && head.v("freight") == row.v("freight")
            && head.v("due") == row.v("due")
        {
            kind = "accept".into();
        }
    }
    let state = match kind.as_str() {
        "accept" => "confirmed",
        "change" => "changed",
        "decline" => {
            let reason = fields::code(cx, "decline_reason", &args["reason"], DECLINES)?;
            check_decline(&reason, &note)?;
            if has_deliveries(cx, order)? {
                return Err(user("error.has_delivery"));
            }
            kept["reason"] = json!(reason);
            "declined"
        }
        _ => return Err(user("bad.answer")),
    };
    kept["kind"] = json!(kind);
    let mut set = json!({ "state": state, "answered_on": on, "answer": kept.to_string() });
    if state == "confirmed" && !kept["due"].is_null() {
        set["due"] = kept["due"].clone();
    }
    cx.set("orders", order, set)?;
    get(cx, order)
}

const CHANGED: &[&str] = &["qty", "price", "unit", "number", "name"];

/// The changed values of each line as they are stored. What is not given stays.
fn read_changes(cx: &Cx, args: &Value, row: &Row) -> Out<Vec<Value>> {
    let rows = lines::of(cx, &lines::ORDER, row.n("id"))?;
    let left = left(cx, row.n("id"))?;
    let mut out = vec![];
    for v in items(args, "lines") {
        let line = rows
            .iter()
            .find(|l| l.v("id") == v["id"])
            .ok_or_else(crate::books::cx::gone)?;
        let given: Value = CHANGED
            .iter()
            .filter(|k| !v[**k].is_null())
            .map(|k| (k.to_string(), v[*k].clone()))
            .collect::<plugin_kit::serde_json::Map<_, _>>()
            .into();
        let no = line.n("no") as usize;
        let mut new = line.clone();
        lines::at(cx, no, fields::merge(cx, fields::ITEM, &given, &mut new))?;
        lines::at(cx, no, fields::merge(cx, lines::PRICED, &given, &mut new))?;
        lines::at(cx, no, lines::check_price(&new))?;
        let there = line.n("qty") - left.get(&line.n("id")).map_or(0, |l| l.to_come);
        if new.n("qty") < there {
            return Err(lines::at::<()>(cx, no, Err(user("bad.less_than_received"))).unwrap_err());
        }
        let mut one = json!({ "id": line.v("id") });
        let mut any = false;
        for key in CHANGED.iter().filter(|k| new.v(k) != line.v(k)) {
            one[*key] = new.v(key);
            any = true;
        }
        if any {
            out.push(one);
        }
    }
    Ok(out)
}

pub fn take(cx: &Cx, args: &Value) -> Rpc {
    let row = in_state(cx, args, |s| matches!(s, "changed" | "confirmed"))?;
    let order = row.n("id");
    if row.s("state") == "changed" {
        let (head, rows) = proposed(&row, &lines::of(cx, &lines::ORDER, order)?);
        lines::write(cx, &lines::ORDER, order, &rows)?;
        cx.set(
            "orders",
            order,
            json!({ "state": "confirmed", "freight": head.v("freight"), "due": head.v("due") }),
        )?;
        recount(cx, order)?;
    }
    get(cx, order)
}

/// Marks an order as replaced by a corrected one, and remembers what it was.
pub fn replace(cx: &Cx, old: &Row) -> Out<()> {
    if !is_out(old) {
        return Err(user("error.undo_clash"));
    }
    cx.set(
        "orders",
        old.n("id"),
        json!({ "state": "replaced", "before_state": old.v("state") }),
    )
}

pub fn revise(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("orders", id(args, "id")?)?;
    if row.s("state") == "replaced"
        && let Some(new) = cx.rows("SELECT id FROM orders WHERE replaces_id = ?1 AND state = 'draft' ORDER BY id DESC LIMIT 1", [row.n("id")])?.first()
    {
        return get(cx, new.n("id"));
    }
    let row = in_state(cx, args, |s| matches!(s, "sent" | "confirmed" | "changed"))?;
    if row.s("got") == "arrived" {
        return Err(user("error.count_first"));
    }
    let left = left(cx, row.n("id"))?;
    let old = lines::of(cx, &lines::ORDER, row.n("id"))?;
    let rows: Vec<Row> = old
        .iter()
        .filter_map(|l| {
            let n = left.get(&l.n("id")).filter(|x| x.to_come > 0)?.to_come;
            let mut line = l.clone().without(&["id", "given_up", "was"]);
            line.put("qty", n);
            Some(line)
        })
        .collect();
    if rows.is_empty() {
        return Err(user("error.nothing_left"));
    }
    let mut head = row.clone().without(&[
        "id",
        "ver",
        "state",
        "approved_by",
        "approved_on",
        "sent_on",
        "answered_on",
        "answer",
        "got",
        "open_left",
        "revised",
        "before_state",
        "total",
        "total_base",
    ]);
    if has_deliveries(cx, row.n("id"))? {
        // Freight and the like stay with what already came. Only a discount as an amount is shared out.
        for (key, none) in [
            ("packing", json!(0)),
            ("freight", json!(0)),
            ("extras", json!("[]")),
        ] {
            head.put(key, none);
        }
        if let Some(off) = row.o("discount") {
            let sum = |rows: &[Row]| {
                sums::add(
                    rows.iter()
                        .map(|l| sums::line(l, row.s("currency")))
                        .collect::<Out<Vec<_>>>()?,
                )
            };
            let (all, rest) = (sum(&old)?, sum(&rows)?);
            head.put(
                "discount",
                num::spread(off, &[rest, (all - rest).max(0)])[0],
            );
        }
    }
    head.put("replaces_id", row.v("id"));
    head.put("date", cx.day.clone());
    replace(cx, &row)?;
    let number = cases::corrected(cx, &row)?;
    let new = insert(cx, row.n("case_id"), Some(number), head, &rows)?;
    get(cx, new)
}

pub fn cancel(cx: &Cx, args: &Value) -> Rpc {
    let row = in_state(cx, args, |s| {
        matches!(s, "sent" | "confirmed" | "changed" | "cancelled")
    })?;
    let order = row.n("id");
    if row.s("state") != "cancelled" {
        if has_deliveries(cx, order)? {
            return Err(user("error.has_delivery"));
        }
        let note = fields::text(cx, "note", &args["note"], 2000)?;
        cx.insert("progress", &Row::of(json!({ "order_id": order, "date": cx.day, "kind": "cancel", "note": note, "at": plugin_kit::now_ms() })))?;
        cx.set("orders", order, json!({ "state": "cancelled" }))?;
    }
    get(cx, order)
}

/// After a no: the quotes open again without the supplier that declined.
pub fn elsewhere(cx: &Cx, args: &Value) -> Rpc {
    let row = in_state(cx, args, |s| s == "declined")?;
    let request = row
        .o("quote_request_id")
        .ok_or_else(|| user("error.no_quotes"))?;
    let doc = cx.need(QUOTE.0, request)?;
    if doc.s("state") != "sent" {
        cx.set(QUOTE.0, request, json!({ "state": "sent" }))?;
    }
    cx.run(
        "UPDATE asked SET state = CASE WHEN EXISTS (SELECT 1 FROM quotes q WHERE q.asked_id = asked.id AND q.old = 0) THEN 'quoted' ELSE 'none' END, state_on = ?2
        WHERE quote_request_id = ?1 AND state = 'lost'",
        (request, &cx.day),
    )?;
    cx.run(
        "UPDATE asked SET hidden = 1 WHERE id = ?1",
        [row.o("asked_id")],
    )?;
    Ok(json!({ "quote_request_id": request }))
}

pub fn finish(cx: &Cx, args: &Value) -> Rpc {
    let row = in_state(cx, args, |s| matches!(s, "sent" | "confirmed" | "changed"))?;
    let order = row.n("id");
    if row.on("open_left") {
        if !has_deliveries(cx, order)? {
            return Err(user("error.no_delivery"));
        }
        give_up(cx, order)?;
        cx.set("orders", order, json!({ "open_left": 0 }))?;
    }
    get(cx, order)
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("orders", id(args, "id")?)?;
    cases::open_case(cx, &row)?;
    if row.s("state") != "draft" {
        return Err(user("error.not_draft"));
    }
    let at = row.n("id");
    let old = row
        .o("replaces_id")
        .map(|id| cx.row("orders", id))
        .transpose()?
        .flatten();
    if let Some(old) = &old {
        cx.set(
            "orders",
            old.n("id"),
            json!({ "state": old.v("before_state") }),
        )?;
    }
    let parts = [
        ("orders", "id", at),
        ("order_lines", "order_id", at),
        ("progress", "order_id", at),
    ];
    undo::delete(
        cx,
        &format!("orders/{at}"),
        &parts,
        Some(("order", at)),
        json!({ "replaces": old.map(|o| o.v("id")) }),
    )
}

pub fn add_progress(cx: &Cx, args: &Value) -> Rpc {
    let order = cx.need("orders", id(args, "order_id")?)?;
    cases::open_case(cx, &order)?;
    if !is_out(&order) {
        return Err(wrong_state(cx, "order_state", &order));
    }
    if s(args, "kind").is_empty() {
        return Err(user("bad.progress"));
    }
    let mut row = Row::default();
    fields::merge(cx, PROGRESS, args, &mut row)?;
    if row.d("due").is_some() {
        let mut set = json!({ "due": row.v("due") });
        let mut old = order.v("due");
        if order.s("state") == "changed" {
            old = proposed(&order, &[]).0.v("due");
            let mut answer = order.j("answer");
            answer["due_moved"] = json!(true);
            set["answer"] = json!(answer.to_string());
        }
        row.put("old_due", old);
        cx.set("orders", order.n("id"), set)?;
    }
    row.put("order_id", order.n("id"));
    row.put("at", plugin_kit::now_ms());
    cx.insert("progress", &row)?;
    get(cx, order.n("id"))
}

pub fn edit_progress(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("progress", id(args, "id")?)?;
    let note = fields::text(cx, "note", &args["note"], 2000)?;
    cx.run(
        "UPDATE progress SET note = ?2 WHERE id = ?1",
        (row.n("id"), note),
    )?;
    get(cx, row.n("order_id"))
}

/// An order goods can come for.
pub fn receiving(cx: &Cx, order: i64) -> Out<Row> {
    let row = cx.need("orders", order)?;
    cases::open_case(cx, &row)?;
    if is_out(&row) {
        Ok(row)
    } else {
        Err(fault(
            "error.state",
            json!({ "state": cx.t(&format!("enum.order_state.{}", row.s("state"))) }),
        ))
    }
}
