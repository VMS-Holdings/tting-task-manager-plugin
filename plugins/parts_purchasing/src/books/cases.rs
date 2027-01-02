//! A case: what one request led to. Gives its numbers, its five steps and its history, and is closed as a whole.
use crate::books::cx::{Cx, Row, id, user_closed};
use crate::books::orders;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// Orders that still count. The others were declined, cancelled or replaced.
pub const LIVE: &str = "('draft', 'sent', 'confirmed', 'changed')";
/// Orders a supplier has.
pub const OUT_THERE: &str = "('sent', 'confirmed', 'changed')";

/// The table of a document, the letters of its number and its counter in `cases`.
#[derive(Clone, Copy)]
pub struct Doc(pub &'static str, &'static str, &'static str);
pub const REQUEST: Doc = Doc("requests", "RQ", "requests");
pub const QUOTE: Doc = Doc("quote_requests", "RF", "quote_requests");
pub const ORDER: Doc = Doc("orders", "PO", "orders");

/// A new case of this year. The counter outlives the cases, so that a number is never given twice.
pub fn new(cx: &Cx, ship: i64, sample: bool) -> Out<i64> {
    let year = i64::from(chrono::Datelike::year(&cx.today));
    let key = format!("seq_{year}");
    let mut seq = db::setting(cx.c, &key)?.as_i64().unwrap_or(0) + 1;
    let taken = |seq: i64| {
        let like = format!("-{:02}-{seq:03}", year % 100);
        cx.count(
            "SELECT (SELECT count(*) FROM requests WHERE number = 'RQ' || ?1) + (SELECT count(*) FROM quote_requests WHERE number = 'RF' || ?1)
                + (SELECT count(*) FROM orders WHERE number = 'PO' || ?1)",
            [like],
        )
    };
    while taken(seq)? > 0 {
        seq += 1;
    }
    db::put_setting(cx.c, &key, &json!(seq))?;
    cx.insert(
        "cases",
        &Row::of(json!({ "year": year, "seq": seq, "ship_id": ship, "sample": i64::from(sample) })),
    )
}

/// "" for the first document of its kind in a case, then -B … -Z, -AA.
pub fn suffix(n: i64) -> String {
    let (mut n, mut out) = (n, String::new());
    if n <= 1 {
        return out;
    }
    while n > 0 {
        n -= 1;
        out.insert(0, char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    format!("-{out}")
}

fn number_of(prefix: &str, case: &Row, n: i64) -> String {
    format!(
        "{prefix}-{:02}-{:03}{}",
        case.n("year") % 100,
        case.n("seq"),
        suffix(n)
    )
}

pub fn is_taken(cx: &Cx, doc: Doc, number: &str, but: Option<i64>) -> Out<bool> {
    Ok(cx.count(
        &format!(
            "SELECT count(*) FROM {} WHERE number = ?1 AND id IS NOT ?2",
            doc.0
        ),
        (number, but),
    )? > 0)
}

/// The next number of its kind.
pub fn number(cx: &Cx, doc: Doc, case_id: i64) -> Out<String> {
    loop {
        cx.run(
            &format!("UPDATE cases SET {0} = {0} + 1 WHERE id = ?1", doc.2),
            [case_id],
        )?;
        let case = cx.need("cases", case_id)?;
        let number = number_of(doc.1, &case, case.n(doc.2));
        if !is_taken(cx, doc, &number, None)? {
            return Ok(number);
        }
    }
}

/// The number of a corrected order: /02 after the first, and no number twice even when a corrected one was deleted.
pub fn corrected(cx: &Cx, old: &Row) -> Out<String> {
    let number = old.s("number");
    let (root, n) = match number.rsplit_once('/') {
        Some((root, n))
            if n.len() >= 2 && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (root, n.parse().unwrap_or(1))
        }
        _ => (number, 1),
    };
    let mut times = old.n("revised");
    loop {
        times += 1;
        let next = format!("{root}/{:02}", n + times);
        if !is_taken(cx, ORDER, &next, None)? {
            cx.run(
                "UPDATE orders SET revised = ?2 WHERE id = ?1",
                (old.n("id"), times),
            )?;
            return Ok(next);
        }
    }
}

/// The case of a document that is to be changed. Nothing in a closed one is.
pub fn open_case(cx: &Cx, doc: &Row) -> Out<Row> {
    let case = cx.need("cases", doc.n("case_id"))?;
    if case.d("closed_on").is_some() {
        Err(user_closed())
    } else {
        Ok(case)
    }
}

/// Moves a case with only this document to another ship.
pub fn move_ship(cx: &Cx, case: &Row, ship: i64) -> Out<()> {
    if case.n("ship_id") == ship {
        return Ok(());
    }
    cx.need("ships", ship)?;
    let n = cx.count(
        "SELECT (SELECT count(*) FROM requests WHERE case_id = ?1) + (SELECT count(*) FROM quote_requests WHERE case_id = ?1)
            + (SELECT count(*) FROM orders WHERE case_id = ?1)",
        [case.n("id")],
    )?;
    if n > 1 {
        return Err(plugin_kit::rpc::user("error.ship_fixed"));
    }
    cx.run(
        "UPDATE cases SET ship_id = ?2 WHERE id = ?1",
        (case.n("id"), ship),
    )?;
    Ok(())
}

#[derive(Default)]
pub struct Facts {
    request: Option<String>,
    quotes: Vec<String>,
    /// State, whether it waits for an approval, what has come.
    orders: Vec<(String, bool, String)>,
    /// Whether any order was ever made.
    ordered: bool,
    closed: bool,
}

impl Facts {
    /// `(step, state, says)` for each of the five.
    pub fn steps(&self) -> [(&'static str, &'static str, &'static str); 5] {
        let request = match self.request.as_deref() {
            None => ("skip", "skipped"),
            Some("approved") => ("done", "approved"),
            Some("returned") => ("back", "returned"),
            Some("waiting") => ("half", "waiting"),
            Some(_) => ("half", "draft"),
        };
        let quote = if self.quotes.is_empty() {
            if self.ordered {
                ("skip", "skipped")
            } else {
                ("none", "none")
            }
        } else if self.quotes.iter().all(|s| s == "done") {
            ("done", "done")
        } else if self.quotes.iter().any(|s| s == "sent") {
            ("half", "sent")
        } else {
            ("half", "draft")
        };
        let any = |f: &dyn Fn(&(String, bool, String)) -> bool| self.orders.iter().any(f);
        let order = if self.orders.is_empty() {
            ("none", "none")
        } else if !any(&|o| o.0 != "confirmed") {
            ("done", "confirmed")
        } else if any(&|o| o.0 == "changed") {
            ("half", "changed")
        } else if any(&|o| o.1) {
            ("half", "needs_approval")
        } else if any(&|o| o.0 == "draft") {
            ("half", "draft")
        } else {
            ("half", "sent")
        };
        let delivery = if !self.orders.is_empty() && !any(&|o| o.2 != "all") {
            ("done", "all")
        } else if any(&|o| o.2 == "arrived") {
            ("half", "arrived")
        } else if any(&|o| !o.2.is_empty()) {
            ("half", "partly")
        } else {
            ("none", "none")
        };
        let close = if self.closed {
            ("done", "closed")
        } else {
            ("none", "open")
        };
        [
            ("request", request),
            ("quote", quote),
            ("order", order),
            ("delivery", delivery),
            ("close", close),
        ]
        .map(|(k, (s, w))| (k, s, w))
    }

    pub fn short(&self) -> Value {
        json!(self.steps().map(|s| s.1))
    }
}

/// The facts of many cases with one question for each table.
pub fn facts(cx: &Cx, cases: &[i64]) -> Out<HashMap<i64, Facts>> {
    let ids = json!(cases).to_string();
    let mut out: HashMap<i64, Facts> = HashMap::new();
    let within = "case_id IN (SELECT value FROM json_each(?1))";
    for r in cx.rows(
        "SELECT id, closed_on FROM cases WHERE id IN (SELECT value FROM json_each(?1))",
        [&ids],
    )? {
        out.entry(r.n("id")).or_default().closed = r.d("closed_on").is_some();
    }
    for r in cx.rows(
        &format!("SELECT case_id, state FROM requests WHERE {within}"),
        [&ids],
    )? {
        out.entry(r.n("case_id")).or_default().request = Some(r.s("state").into());
    }
    for r in cx.rows(
        &format!("SELECT case_id, state FROM quote_requests WHERE {within}"),
        [&ids],
    )? {
        out.entry(r.n("case_id"))
            .or_default()
            .quotes
            .push(r.s("state").into());
    }
    let sql = format!(
        "SELECT case_id, state, got, state IN {LIVE} AS live, {} AS ask FROM orders o WHERE {within}",
        orders::needs_approval(cx)?
    );
    for r in cx.rows(&sql, [&ids])? {
        let f = out.entry(r.n("case_id")).or_default();
        f.ordered = true;
        if r.on("live") {
            f.orders
                .push((r.s("state").into(), r.on("ask"), r.s("got").into()));
        }
    }
    Ok(out)
}

/// The `Case` of the contract.
pub fn case(cx: &Cx, case_id: i64) -> Rpc {
    let row = cx.need("cases", case_id)?;
    let facts = facts(cx, &[case_id])?;
    let steps: Vec<Value> = facts[&case_id]
        .steps()
        .iter()
        .map(|(k, s, w)| json!({ "step": k, "state": s, "says": w }))
        .collect();
    let sql = "SELECT 'request' AS kind, id, number, date, state, CASE WHEN approved_by <> '' THEN approved_by ELSE requester END AS who, 1 AS o
            FROM requests WHERE case_id = ?1
        UNION ALL SELECT 'quote_request', id, number, date, state, '', 2 FROM quote_requests WHERE case_id = ?1
        UNION ALL SELECT 'quote', r.id, q.number, q.date, 'quoted', s.name, 3 FROM quotes q JOIN asked a ON a.id = q.asked_id
            JOIN suppliers s ON s.id = a.supplier_id JOIN quote_requests r ON r.id = a.quote_request_id WHERE r.case_id = ?1 AND q.old = 0
        UNION ALL SELECT 'order', o.id, o.number, o.date, o.state, coalesce(s.name, ''), 4 FROM orders o
            LEFT JOIN suppliers s ON s.id = o.supplier_id WHERE o.case_id = ?1
        UNION ALL SELECT 'delivery', d.id, o.number, d.date, d.state, coalesce(s.name, ''), 5 FROM deliveries d JOIN orders o ON o.id = d.order_id
            LEFT JOIN suppliers s ON s.id = o.supplier_id WHERE o.case_id = ?1
        ORDER BY date, o, id";
    let history: Vec<Value> = cx
        .rows(sql, [case_id])?
        .into_iter()
        .map(|r| Value::Object(r.without(&["o"]).0))
        .collect();
    Ok(
        json!({ "id": case_id, "closed_on": row.v("closed_on"), "steps": steps, "history": history }),
    )
}

pub fn close(cx: &Cx, args: &Value) -> Rpc {
    let case_id = id(args, "id")?;
    let case = cx.need("cases", case_id)?;
    if let Some(day) = case.d("closed_on") {
        return Ok(json!({ "closed_on": day }));
    }
    let open = cx.rows(
        &format!(
            "SELECT id FROM orders WHERE case_id = ?1 AND state IN {OUT_THERE} AND open_left = 1"
        ),
        [case_id],
    )?;
    let mut lines = 0;
    for o in &open {
        lines += orders::left(cx, o.n("id"))?
            .values()
            .filter(|l| l.to_come > 0)
            .count();
    }
    let drafts = cx.count(
        "SELECT (SELECT count(*) FROM requests WHERE case_id = ?1 AND state <> 'approved')
            + (SELECT count(*) FROM quote_requests WHERE case_id = ?1 AND state = 'draft') + (SELECT count(*) FROM orders WHERE case_id = ?1 AND state = 'draft')
            + (SELECT count(*) FROM deliveries d JOIN orders o ON o.id = d.order_id WHERE o.case_id = ?1 AND d.state = 'arrived')",
        [case_id],
    )?;
    if (lines > 0 || drafts > 0) && args["sure"] != true {
        return Ok(json!({ "left": { "lines": lines, "drafts": drafts } }));
    }
    for o in &open {
        orders::give_up(cx, o.n("id"))?;
    }
    cx.run(
        "UPDATE cases SET closed_on = ?2 WHERE id = ?1",
        (case_id, &cx.day),
    )?;
    Ok(json!({ "closed_on": cx.day }))
}

pub fn open(cx: &Cx, args: &Value) -> Rpc {
    let case_id = id(args, "id")?;
    cx.need("cases", case_id)?;
    cx.run("UPDATE cases SET closed_on = NULL WHERE id = ?1", [case_id])?;
    Ok(json!({ "closed_on": null }))
}
