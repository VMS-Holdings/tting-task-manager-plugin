//! What waits for somebody, all documents together.
use crate::books::cx::{Cx, Row, opt_id};
use crate::books::lists::List;
use crate::books::stock::{BY_WEIGHT, ON_BOARD};
use crate::books::{clock, orders, quotes, requests};
use crate::num;
use chrono::Datelike;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Value, json};

const TODO: i64 = 8;
const LOW: usize = 5;

fn flag<'l>(l: &'l List, key: &str) -> &'l str {
    l.flags
        .iter()
        .find(|f| f.key == key)
        .map_or("0", |f| &f.sql)
}

/// How many documents of open cases answer to each condition, in one reading. `?1` is a ship or null for all.
fn tally(cx: &Cx, table: &str, what: &[(&str, &str)], ship: Option<i64>) -> Out<Row> {
    let sums: Vec<String> = what
        .iter()
        .map(|(key, sql)| format!("coalesce(sum({sql}), 0) AS {key}"))
        .collect();
    let sql = format!(
        "SELECT {} FROM {table} d JOIN cases k ON k.id = d.case_id WHERE k.closed_on IS NULL AND (?1 IS NULL OR k.ship_id = ?1)",
        sums.join(", ")
    );
    Ok(cx.rows(&sql, [ship])?.pop().unwrap_or_default())
}

struct Waits {
    requests: Row,
    quotes: Row,
    orders: Row,
    to_count: i64,
    low: i64,
}

fn waits(cx: &Cx, ship: Option<i64>) -> Out<Waits> {
    let (q, o, to_close) = (
        quotes::list_of(cx),
        orders::list_of(cx)?,
        requests::to_close(),
    );
    let requests = [
        ("n", "1"),
        ("urgent", "d.urgency = 'high'"),
        ("waiting", "d.state = 'waiting'"),
        ("returned", "d.state = 'returned'"),
        ("to_close", to_close.as_str()),
    ];
    let (send, late, pick) = (
        flag(&q, "to_send"),
        flag(&q, "reply_late"),
        flag(&q, "to_pick"),
    );
    let touch = format!("({send} OR {late} OR {pick})");
    let quotes = [
        ("n", "d.state <> 'done'"),
        ("to_send", send),
        ("reply_late", late),
        ("to_pick", pick),
        ("touch", touch.as_str()),
    ];
    let orders = [
        (
            "n",
            "d.state IN ('draft', 'sent', 'confirmed', 'changed') AND d.got <> 'all'",
        ),
        ("needs_approval", flag(&o, "needs_approval")),
        ("to_send", flag(&o, "to_send")),
        ("answer_late", flag(&o, "answer_late")),
        ("changed", "d.state = 'changed'"),
        (
            "due",
            "d.state IN ('sent', 'confirmed', 'changed') AND d.got <> 'all'",
        ),
        ("late", flag(&o, "delivery_late")),
    ];
    let low = format!("SELECT count(*) FROM ({ON_BOARD}) b WHERE b.low");
    let arrived = "SELECT count(*) FROM deliveries d JOIN orders o ON o.id = d.order_id JOIN cases k ON k.id = o.case_id
        WHERE d.state = 'arrived' AND k.closed_on IS NULL AND (?1 IS NULL OR k.ship_id = ?1)";
    Ok(Waits {
        requests: tally(cx, "requests", &requests, ship)?,
        quotes: tally(cx, "quote_requests", &quotes, ship)?,
        orders: tally(cx, "orders", &orders, ship)?,
        to_count: cx.count(arrived, [ship])?,
        low: cx.count(&low, [ship])?,
    })
}

/// The numbers next to the menu, and how many of them are late.
pub fn counts(cx: &Cx, ship: Option<i64>) -> Out<(Value, Value)> {
    let w = waits(cx, ship)?;
    let orders = w.orders.n("needs_approval")
        + w.orders.n("to_send")
        + w.orders.n("answer_late")
        + w.orders.n("changed");
    let counts = json!({ "stock": w.low, "requests": w.requests.n("waiting") + w.requests.n("returned"), "quotes": w.quotes.n("touch"),
        "orders": orders, "deliveries": w.orders.n("late") + w.to_count });
    Ok((
        counts,
        json!({ "orders": w.orders.v("answer_late"), "deliveries": w.orders.v("late") }),
    ))
}

/// One kind of thing to do: its rank and kind, the first part of its place, the day it waits since, how many are in it.
struct Todo<'a>(i32, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str);

/// The oldest first of each kind, the kinds in the order in which they are pressing.
fn todo(cx: &Cx, ship: Option<i64>, all_of_it: bool) -> Out<(Vec<Value>, i64)> {
    let (q, o) = (quotes::list_of(cx), orders::list_of(cx)?);
    let lines = "SELECT count(*) FROM order_lines l WHERE l.order_id = d.id";
    let asked = "SELECT count(*) FROM asked a WHERE a.quote_request_id = d.id";
    let quoted = format!("{asked} AND a.state = 'quoted'");
    let silent = format!("{asked} AND a.state IN ('none', 'seen')");
    let last = "(SELECT max(a.state_on) FROM asked a WHERE a.quote_request_id = d.id)";
    let wanted = "SELECT count(*) FROM request_lines l WHERE l.request_id = d.id";
    let came = "SELECT count(*) FROM delivery_lines l WHERE l.delivery_id = d.id";
    let all = [
        Todo(
            1,
            "delivery_late",
            "orders",
            "d.due",
            lines,
            "orders",
            flag(&o, "delivery_late"),
        ),
        Todo(
            2,
            "reply_late",
            "quotes",
            "d.reply_by",
            &silent,
            "quote_requests",
            flag(&q, "reply_late"),
        ),
        Todo(
            3,
            "waiting",
            "requests",
            "coalesce(d.waiting_since, d.date)",
            wanted,
            "requests",
            "d.state = 'waiting'",
        ),
        Todo(
            3,
            "waiting",
            "orders",
            "d.date",
            lines,
            "orders",
            flag(&o, "needs_approval"),
        ),
        Todo(
            4,
            "to_pick",
            "quotes",
            last,
            &quoted,
            "quote_requests",
            flag(&q, "to_pick"),
        ),
        Todo(
            5,
            "to_count",
            "deliveries",
            "d.date",
            came,
            "deliveries",
            "d.state = 'arrived'",
        ),
        Todo(
            6,
            "to_send",
            "quotes",
            "d.date",
            asked,
            "quote_requests",
            flag(&q, "to_send"),
        ),
        Todo(
            6,
            "to_send",
            "orders",
            "d.date",
            lines,
            "orders",
            flag(&o, "to_send"),
        ),
    ];
    let all = all.map(|Todo(rank, kind, page, since, n, table, only)| {
        // A delivery has neither a case nor a number of its own.
        let (order, doc) = if table == "deliveries" { ("JOIN orders o ON o.id = d.order_id", "o") } else { ("", "d") };
        let end = if kind == "to_pick" { "/compare" } else { "" };
        format!(
            "SELECT {rank} AS rank, '{kind}' AS kind, '{page}/' || d.id || '{end}' AS place, {doc}.number AS number, {doc}.title AS title,
                {since} AS since, ({n}) AS n, k.ship_id, h.name AS ship
            FROM {table} d {order} JOIN cases k ON k.id = {doc}.case_id JOIN ships h ON h.id = k.ship_id
            WHERE k.closed_on IS NULL AND (?1 IS NULL OR k.ship_id = ?1) AND {only}"
        )
    });
    let sql = format!(
        "SELECT *, count(*) OVER () AS total FROM ({}) ORDER BY rank, since, number LIMIT {}",
        all.join(" UNION ALL "),
        if all_of_it { -1 } else { TODO }
    );
    let rows = cx.rows(&sql, [ship])?;
    let more = rows.first().map_or(0, |r| r.n("total")) - rows.len() as i64;
    let rows = rows.iter().map(|r| {
        json!({ "kind": r.v("kind"), "place": r.v("place"), "number": r.v("number"), "ship": { "id": r.v("ship_id"), "name": r.v("ship") },
            "title": r.v("title"), "days": clock::late(r.d("since"), cx.today), "n": r.v("n") })
    });
    Ok((rows.collect(), more))
}

pub fn home(cx: &Cx, args: &Value) -> Rpc {
    let ship = opt_id(args, "ship");
    let w = waits(cx, ship)?;
    let (todo, more) = todo(cx, ship, args["all"] == true)?;
    let sql = format!(
        "SELECT p.id, p.name, p.unit, p.weight, b.qty, b.min, b.ship_id, h.name AS ship FROM ({ON_BOARD}) b JOIN parts p ON p.id = b.part_id
        JOIN ships h ON h.id = b.ship_id WHERE b.low ORDER BY {BY_WEIGHT}, CAST(b.qty AS REAL) / b.min, p.name, p.id, h.name LIMIT {LOW}"
    );
    let low: Vec<Value> = cx
        .rows(&sql, [ship])?
        .iter()
        .map(|r| {
            json!({ "part_id": r.v("id"), "ship": { "id": r.v("ship_id"), "name": r.v("ship") }, "name": r.v("name"), "unit": r.v("unit"),
                "weight": r.v("weight"), "qty": num::qty(r.n("qty")), "min": num::qty(r.n("min")) })
        })
        .collect();
    let due = "SELECT count(*) AS due, coalesce(sum(d.got = 'all'), 0) AS done FROM orders d JOIN cases k ON k.id = d.case_id
        WHERE d.state IN ('sent', 'confirmed', 'changed') AND substr(d.due, 1, 7) = ?2 AND (?1 IS NULL OR k.ship_id = ?1)";
    let due = cx
        .rows(due, (ship, &cx.day[..7]))?
        .pop()
        .unwrap_or_default();
    Ok(json!({
        "request": w.requests.only(&["n", "urgent", "waiting", "to_close"]).0,
        "quote": w.quotes.only(&["n", "to_send", "reply_late", "to_pick"]).0,
        "order": w.orders.only(&["n", "needs_approval", "to_send", "answer_late"]).0,
        "delivery": { "n": w.orders.v("due"), "late": w.orders.v("late"), "to_count": w.to_count },
        "todo": todo, "todo_more": more, "low": low, "low_n": w.low, "month": { "due": due.v("due"), "done": due.v("done") },
        "half_year": half_year(cx, ship)? }))
}

/// Requests and orders of this month and the five before it. Drafts and orders that were replaced are none.
fn half_year(cx: &Cx, ship: Option<i64>) -> Out<Vec<Value>> {
    let first = cx.today.with_day(1).unwrap_or(cx.today);
    let since = clock::months_back(first, 5).to_string();
    let by_month = |table: &str, only: &str| {
        let sql = format!(
            "SELECT substr(d.date, 1, 7) AS month, count(*) AS n FROM {table} d JOIN cases k ON k.id = d.case_id
            WHERE d.date >= ?2 AND (?1 IS NULL OR k.ship_id = ?1) AND {only} GROUP BY 1"
        );
        cx.rows(&sql, (ship, &since))
    };
    let (asked, ordered) = (
        by_month("requests", "1")?,
        by_month("orders", "d.state NOT IN ('draft', 'replaced')")?,
    );
    let n = |rows: &[Row], month: &str| {
        rows.iter()
            .find(|r| r.s("month") == month)
            .map_or(0, |r| r.n("n"))
    };
    let months = (0..6).rev().map(|i| {
        let month = clock::months_back(first, i).to_string()[..7].to_string();
        json!({ "month": month, "requests": n(&asked, &month), "orders": n(&ordered, &month) })
    });
    Ok(months.collect())
}
