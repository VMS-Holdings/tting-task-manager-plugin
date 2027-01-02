//! Purchase requests: written, approved or sent back.
use crate::books::cases::{self, LIVE, REQUEST};
use crate::books::cx::{Cx, Row, fault, id, list as items, opt_id};
use crate::books::fields::{self, Found, Kind, Spec};
use crate::books::lists::{List, PAGE, flag, list as page};
use crate::books::{lines, stock, undo};
use crate::num;
use plugin_kit::rpc::{Out, Rpc, USER_ERROR, user};
use plugin_kit::serde_json::{Value, json};

const SPEC: &Spec = &[
    ("title", Kind::Text(200)),
    (
        "kind",
        Kind::Code(
            "request_kind",
            &["general", "repair", "provisions", "onsite"],
        ),
    ),
    ("class", Kind::Code("class", fields::CLASSES)),
    ("requester", Kind::Text(60)),
    ("date", Kind::MustDay),
    ("needed", Kind::Day),
    ("urgency", Kind::Code("urgency", &["normal", "high", "low"])),
    ("reason", Kind::Text(2000)),
    ("memo", Kind::Text(4000)),
];

/// Everything of a case came, and it still waits to be closed.
pub fn to_close() -> String {
    format!(
        "(k.closed_on IS NULL AND EXISTS (SELECT 1 FROM orders o WHERE o.case_id = k.id AND o.state IN {LIVE})
            AND NOT EXISTS (SELECT 1 FROM orders o WHERE o.case_id = k.id AND o.state IN {LIVE} AND o.got <> 'all'))"
    )
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let l = List {
        from: "requests d JOIN cases k ON k.id = d.case_id JOIN ships h ON h.id = k.ship_id".into(),
        more: ", NULL AS supplier",
        number: "d.number",
        title: "d.title",
        text: "d.number LIKE ?1 ESCAPE '\\' OR d.title LIKE ?1 ESCAPE '\\' OR d.requester LIKE ?1 ESCAPE '\\' OR EXISTS (SELECT 1 FROM request_lines l
            WHERE l.request_id = d.id AND (l.name LIKE ?1 ESCAPE '\\' OR l.number LIKE ?1 ESCAPE '\\'))",
        due: "d.needed",
        states: &["draft", "waiting", "approved", "returned"],
        flags: vec![flag("urgent", "d.urgency = 'high'", true), flag("to_close", to_close(), false)],
        late: None,
        page: PAGE,
    };
    Ok(page(cx, &l, args)?.done(|_, _| {}))
}

/// The lines, each with what of it went into orders.
fn with_ordered(cx: &Cx, request: i64) -> Out<Vec<Row>> {
    cx.rows(&format!("SELECT rl.*, {} AS ordered FROM request_lines rl WHERE rl.request_id = ?1 ORDER BY rl.no, rl.id", stock::ordered_sql(true)), [request])
}

/// What of a request is in no order yet, as lines of another document.
pub fn remaining(cx: &Cx, request: i64) -> Out<Vec<Row>> {
    let rows = with_ordered(cx, request)?
        .into_iter()
        .filter(|r| r.n("qty") > r.n("ordered"));
    Ok(rows
        .map(|r| {
            let mut line = r.only(lines::COLUMNS);
            line.put("qty", r.n("qty") - r.n("ordered"));
            line.put("request_line_id", r.v("id"));
            line
        })
        .collect())
}

/// How many quote requests and orders came from it.
fn led_to(cx: &Cx, request: i64) -> Out<i64> {
    cx.count("SELECT (SELECT count(*) FROM quote_requests WHERE request_id = ?1) + (SELECT count(*) FROM orders WHERE request_id = ?1)", [request])
}

pub fn get(cx: &Cx, request: i64) -> Rpc {
    let row = cx.need("requests", request)?;
    let case = cx.need("cases", row.n("case_id"))?;
    let lines: Vec<Value> = with_ordered(cx, request)?
        .iter()
        .map(|r| {
            let mut item = lines::item(r);
            item["ordered"] = num::qty(r.n("ordered"));
            item
        })
        .collect();
    let open = case.d("closed_on").is_none();
    let is = |states: &[&str]| open && states.contains(&row.s("state"));
    let can = json!({ "edit": is(&["draft", "returned"]), "delete": is(&["draft", "returned"]), "submit": is(&["draft"]), "withdraw": is(&["waiting"]),
        "approve": is(&["waiting"]), "unapprove": is(&["approved"]) && led_to(cx, request)? == 0, "quote": is(&["approved"]), "order": is(&["approved"]),
        "close": open, "open": !open });
    let mut out = Value::Object(fields::view(SPEC, &row));
    for key in [
        "id",
        "ver",
        "number",
        "state",
        "approved_by",
        "approved_on",
        "returned_reason",
    ] {
        out[key] = row.v(key);
    }
    out["ship"] = cx.ship(case.n("ship_id"))?;
    out["sample"] = json!(case.on("sample"));
    out["case"] = cases::case(cx, case.n("id"))?;
    out["lines"] = json!(lines);
    out["files"] = lines::files(cx, "request", request)?;
    out["can"] = can;
    Ok(out)
}

/// A number written by hand. None keeps the one there is.
pub fn own_number(
    cx: &Cx,
    doc: cases::Doc,
    fields: &Value,
    but: Option<i64>,
) -> Out<Option<String>> {
    let number = fields::text(cx, "number", &fields["number"], 40)?;
    if !number.is_empty() && cases::is_taken(cx, doc, &number, but)? {
        return Err(fault("error.number_taken", json!({ "number": number })));
    }
    Ok(Some(number).filter(|n| !n.is_empty()))
}

fn create(cx: &Cx, ship: i64, sample: bool, mut row: Row, rows: &[Row]) -> Out<i64> {
    cx.need("ships", ship)?;
    let case = cases::new(cx, ship, sample)?;
    row.put("case_id", case);
    if row.s("number").is_empty() {
        row.put("number", cases::number(cx, REQUEST, case)?);
    } else {
        cx.run("UPDATE cases SET requests = 1 WHERE id = ?1", [case])?;
    }
    row.put("sample", i64::from(sample));
    let request = cx.insert("requests", &row)?;
    lines::write(cx, &lines::REQUEST, request, rows)?;
    Ok(request)
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let now = match fields::find(cx, "requests", args, |r| {
        matches!(r.s("state"), "draft" | "returned")
    })? {
        Found::Stop(v) => return Ok(v),
        Found::New => None,
        Found::Here(row) => Some(row),
    };
    let f = &args["fields"];
    let old = match &now {
        Some(r) => lines::of(cx, &lines::REQUEST, r.n("id"))?,
        None => vec![],
    };
    let mut mine = now.clone().unwrap_or_default();
    fields::merge(cx, SPEC, f, &mut mine)?;
    if let Some(n) = own_number(cx, REQUEST, f, mine.o("id"))? {
        mine.put("number", n);
    }
    let rows = match args["lines"].as_array() {
        Some(given) => lines::read(cx, &lines::REQUEST, given, &old)?,
        None => old.clone(),
    };
    let Some(now) = now else {
        let ship = opt_id(f, "ship_id").ok_or_else(|| user("bad.ship"))?;
        let new = create(cx, ship, false, mine, &rows)?;
        return get(cx, new);
    };
    let case = cases::open_case(cx, &now)?;
    let ship = opt_id(f, "ship_id").unwrap_or(case.n("ship_id"));
    let mut differ = fields::differences(cx, SPEC, &now, &mine);
    differ.extend(fields::differ(
        "number",
        now.s("number").into(),
        mine.s("number").into(),
    ));
    differ.extend(ship_differs(cx, case.n("ship_id"), ship)?);
    differ.extend(lines::differ(&lines::REQUEST, &old, &rows));
    if let Some(stop) = fields::conflict(args, &now, differ) {
        return Ok(stop);
    }
    cases::move_ship(cx, &case, ship)?;
    mine.put("state", "draft");
    let request = now.n("id");
    cx.set(
        "requests",
        request,
        Value::Object(mine.without(&["id", "ver"]).0),
    )?;
    lines::write(cx, &lines::REQUEST, request, &rows)?;
    get(cx, request)
}

pub fn ship_differs(cx: &Cx, now: i64, mine: i64) -> Out<Option<Value>> {
    let name = |id: i64| -> Out<String> {
        Ok(cx.ship(id)?["name"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    };
    Ok(if now == mine {
        None
    } else {
        fields::differ("ship_id", name(now)?, name(mine)?)
    })
}

/// The request in a state it can leave, or None when it is where it should go already.
fn moving(cx: &Cx, request: i64, from: &str, to: &str) -> Out<Option<Row>> {
    let row = cx.need("requests", request)?;
    if row.s("state") == to {
        return Ok(None);
    }
    cases::open_case(cx, &row)?;
    if row.s("state") != from {
        return Err(wrong_state(cx, "request_state", &row));
    }
    Ok(Some(row))
}

pub fn wrong_state(cx: &Cx, set: &str, row: &Row) -> plugin_kit::rpc::Fault {
    fault(
        "error.state",
        json!({ "state": cx.t(&format!("enum.{set}.{}", row.s("state"))) }),
    )
}

pub fn submit(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    if moving(cx, request, "draft", "waiting")?.is_some() {
        if cx.count(
            "SELECT count(*) FROM request_lines WHERE request_id = ?1",
            [request],
        )? == 0
        {
            return Err(user("error.no_lines"));
        }
        cx.set(
            "requests",
            request,
            json!({ "state": "waiting", "waiting_since": cx.day, "returned_reason": "" }),
        )?;
    }
    get(cx, request)
}

pub fn withdraw(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    if moving(cx, request, "waiting", "draft")?.is_some() {
        cx.set(
            "requests",
            request,
            json!({ "state": "draft", "waiting_since": null }),
        )?;
    }
    get(cx, request)
}

/// The name of who approves: the given one, else the one of the settings.
pub fn approver(cx: &Cx, args: &Value) -> Out<String> {
    let by = fields::text(cx, "approver", &args["by"], 60)?;
    let by = if by.is_empty() {
        cx.pref("approver")?
            .as_str()
            .unwrap_or_default()
            .to_string()
    } else {
        by
    };
    if by.is_empty() {
        Err(user("error.approver"))
    } else {
        Ok(by)
    }
}

/// Each on its own: what cannot be approved is told and holds up no other.
pub fn each(cx: &Cx, args: &Value, table: &str, one: impl Fn(i64) -> Out<()>) -> Rpc {
    let (mut done, mut failed) = (vec![], vec![]);
    for id in items(args, "ids").iter().filter_map(Value::as_i64) {
        match one(id) {
            Ok(()) => done.push(id),
            Err(e) if e.0 == USER_ERROR => {
                let number = cx
                    .row(table, id)?
                    .map(|r| r.s("number").to_string())
                    .unwrap_or_default();
                failed.push(json!({ "id": id, "number": number, "why": e.1 }));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(json!({ "done": done, "failed": failed }))
}

pub fn approve(cx: &Cx, args: &Value) -> Rpc {
    let by = approver(cx, args)?;
    each(cx, args, "requests", |request| {
        if moving(cx, request, "waiting", "approved")?.is_some() {
            cx.set(
                "requests",
                request,
                json!({ "state": "approved", "approved_by": by, "approved_on": cx.day }),
            )?;
        }
        Ok(())
    })
}

pub fn unapprove(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    if moving(cx, request, "approved", "waiting")?.is_some() {
        if led_to(cx, request)? > 0 {
            return Err(user("error.led_on"));
        }
        cx.set(
            "requests",
            request,
            json!({ "state": "waiting", "approved_by": "", "approved_on": null }),
        )?;
    }
    get(cx, request)
}

pub fn send_back(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    let reason = fields::text(cx, "reason", &args["reason"], 500)?;
    if reason.is_empty() {
        return Err(user("bad.reason"));
    }
    if moving(cx, request, "waiting", "returned")?.is_some() {
        cx.set(
            "requests",
            request,
            json!({ "state": "returned", "returned_reason": reason, "waiting_since": null }),
        )?;
    }
    get(cx, request)
}

pub fn copy(cx: &Cx, args: &Value) -> Rpc {
    let from = id(args, "id")?;
    let (table, of) = if args["kind"] == "order" {
        ("orders", lines::ORDER)
    } else {
        ("requests", lines::REQUEST)
    };
    let doc = cx.need(table, from)?;
    let case = cx.need("cases", doc.n("case_id"))?;
    let request = match table {
        "requests" => Some(doc.clone()),
        _ => match doc.o("request_id") {
            Some(r) => cx.row("requests", r)?,
            None => None,
        },
    };
    let mut row = Row::of(json!({ "title": doc.s("title"), "date": cx.day }));
    for key in ["kind", "class", "requester", "urgency", "reason", "memo"] {
        if let Some(r) = &request {
            row.put(key, r.v(key));
        }
    }
    let rows: Vec<Row> = lines::of(cx, &of, from)?
        .iter()
        .map(|r| r.only(lines::COLUMNS))
        .collect();
    let new = create(cx, case.n("ship_id"), case.on("sample"), row, &rows)?;
    get(cx, new)
}

/// A draft with what is low on a ship. On a ship of the examples it belongs to them, when all its parts do.
pub fn fill(cx: &Cx, args: &Value) -> Rpc {
    let ship = cx.need("ships", id(args, "ship_id")?)?;
    let given = items(args, "rows");
    if given.is_empty() {
        return Err(user("error.no_lines"));
    }
    let (mut rows, mut sample) = (vec![], ship.on("sample"));
    for v in given {
        let part = cx.need("parts", id(v, "part_id")?)?;
        sample &= part.on("sample");
        rows.push(json!({ "part_id": part.v("id"), "qty": v["qty"] }));
    }
    let rows = lines::read(cx, &lines::REQUEST, &rows, &[])?;
    let row = Row::of(json!({ "title": cx.t("request.fill_title"), "date": cx.day }));
    let new = create(cx, ship.n("id"), sample, row, &rows)?;
    get(cx, new)
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("requests", id(args, "id")?)?;
    cases::open_case(cx, &row)?;
    if !matches!(row.s("state"), "draft" | "returned") {
        return Err(user("error.not_draft"));
    }
    let at = row.n("id");
    let parts = [("requests", "id", at), ("request_lines", "request_id", at)];
    undo::delete(
        cx,
        &format!("requests/{at}"),
        &parts,
        Some(("request", at)),
        Value::Null,
    )
}

/// A request that quotes or orders may be made from.
pub fn approved(cx: &Cx, request: i64) -> Out<Row> {
    let row = cx.need("requests", request)?;
    if row.s("state") == "approved" {
        Ok(row)
    } else {
        Err(user("error.not_approved"))
    }
}

/// Notes for each new line from which line of the request it was taken: `request_line_id`, or its `id` in a document that is new itself.
pub fn note_origin(cx: &Cx, given: &[Value], rows: &mut [Row], request: i64, new: bool) -> Out<()> {
    let own: Vec<i64> = lines::of(cx, &lines::REQUEST, request)?
        .iter()
        .map(|r| r.n("id"))
        .collect();
    for (v, row) in given
        .iter()
        .zip(rows)
        .filter(|(_, r)| r.o("request_line_id").is_none())
    {
        let from = opt_id(v, "request_line_id").or(if new { opt_id(v, "id") } else { None });
        row.put("request_line_id", from.filter(|id| own.contains(id)));
    }
    Ok(())
}
