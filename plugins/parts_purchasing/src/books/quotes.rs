//! Quote requests, the suppliers asked, and what each answered.
use crate::books::cases::{self, LIVE, QUOTE};
use crate::books::cx::{Cx, Row, fault, id, list as items, opt_id};
use crate::books::fields::{self, DECLINES, Found, Kind, QUALITIES, Spec, TERMS};
use crate::books::lists::{List, PAGE, flag, list as page};
use crate::books::requests::{self, own_number, ship_differs, wrong_state};
use crate::books::sums::{self, MONEY, Sum};
use crate::books::{clock, lines, undo};
use crate::num;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const SPEC: &Spec = &[
    ("title", Kind::Text(200)),
    ("date", Kind::MustDay),
    ("reply_by", Kind::Day),
    ("needed", Kind::Day),
    ("port", Kind::Text(120)),
    ("eta", Kind::Day),
    ("etd", Kind::Day),
    ("terms", Kind::Code("terms", TERMS)),
    ("terms_place", Kind::Text(200)),
    ("base", Kind::Currency),
    ("memo", Kind::Text(4000)),
];
const HEAD: &Spec = &[
    ("number", Kind::Text(80)),
    ("valid_until", Kind::Day),
    ("payment", Kind::Text(200)),
    ("terms", Kind::Code("terms", TERMS)),
    ("memo", Kind::Text(2000)),
    ("source", Kind::Text(30_000)),
];
const LINE: &Spec = &[
    ("price", Kind::MaybePrice),
    ("discount", Kind::Off),
    ("discount_pct", Kind::Pct),
    ("days", Kind::Days(3650)),
    ("quality", Kind::Code("quality", QUALITIES)),
    ("number", Kind::Text(80)),
    ("name", Kind::Text(512)),
    ("memo", Kind::Text(1000)),
    ("declined", Kind::Code("decline", DECLINES)),
    ("decline_note", Kind::Text(500)),
];
pub const SUPPLIERS_TOP: usize = 10;

fn pending(day: &str) -> [String; 2] {
    let open = "EXISTS (SELECT 1 FROM asked a WHERE a.quote_request_id = d.id AND a.state IN ('none', 'seen'))";
    let late =
        format!("(k.closed_on IS NULL AND d.state = 'sent' AND d.reply_by < '{day}' AND {open})");
    let pick = format!(
        "(k.closed_on IS NULL AND d.state = 'sent' AND EXISTS (SELECT 1 FROM asked a WHERE a.quote_request_id = d.id AND a.state = 'quoted')
            AND NOT EXISTS (SELECT 1 FROM orders o WHERE o.quote_request_id = d.id AND o.state IN {LIVE}) AND NOT (d.reply_by >= '{day}' AND {open}))"
    );
    [late, pick]
}

pub fn list_of(cx: &Cx) -> List {
    let [late, pick] = pending(&cx.day);
    List {
        from: "quote_requests d JOIN cases k ON k.id = d.case_id JOIN ships h ON h.id = k.ship_id".into(),
        more: ", NULL AS supplier, (SELECT count(*) FROM asked a WHERE a.quote_request_id = d.id) AS asked,
            (SELECT count(*) FROM asked a WHERE a.quote_request_id = d.id AND a.state NOT IN ('none', 'seen')) AS answered,
            (SELECT count(*) FROM asked a WHERE a.quote_request_id = d.id AND a.state = 'quoted') AS quoted",
        number: "d.number",
        title: "d.title",
        text: "d.number LIKE ?1 ESCAPE '\\' OR d.title LIKE ?1 ESCAPE '\\' OR EXISTS (SELECT 1 FROM quote_request_lines l WHERE l.quote_request_id = d.id
            AND (l.name LIKE ?1 ESCAPE '\\' OR l.number LIKE ?1 ESCAPE '\\')) OR EXISTS (SELECT 1 FROM asked a JOIN suppliers s ON s.id = a.supplier_id
            WHERE a.quote_request_id = d.id AND s.name LIKE ?1 ESCAPE '\\')",
        due: "d.reply_by",
        states: &["draft", "sent", "done"],
        flags: vec![
            flag("reply_late", late, true),
            flag("to_pick", pick, true),
            flag("to_send", "(k.closed_on IS NULL AND d.state = 'draft')", false),
        ],
        late: Some(("reply_late", "due")),
        page: PAGE,
    }
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    Ok(page(cx, &list_of(cx), args)?
        .done(|v, r| v["asked"] = json!({ "all": r.v("asked"), "answered": r.v("answered") })))
}

/// What a supplier answered last, or one of the answers before it.
pub struct Quote {
    pub head: Row,
    pub lines: Vec<Row>,
    pub sum: Sum,
}

impl Quote {
    pub fn line(&self, of: i64) -> Option<&Row> {
        self.lines.iter().find(|l| l.o("line_id") == Some(of))
    }

    /// Lines with a price, of those that were asked for.
    pub fn priced(&self) -> impl Iterator<Item = &Row> {
        self.lines
            .iter()
            .filter(|l| l.o("line_id").is_some() && has_price(l))
    }

    pub fn days(&self) -> Option<i64> {
        self.priced().filter_map(|l| l.o("days")).max()
    }

    pub fn expired(&self, today: &str) -> bool {
        self.head.d("valid_until").is_some_and(|d| d < today)
    }
}

pub fn has_price(line: &Row) -> bool {
    line.o("price").is_some() && line.s("declined").is_empty()
}

pub fn quote(cx: &Cx, asked: i64, old: i64) -> Out<Option<Quote>> {
    let Some(head) = cx
        .rows(
            "SELECT * FROM quotes WHERE asked_id = ?1 AND old = ?2",
            (asked, old),
        )?
        .pop()
    else {
        return Ok(None);
    };
    let lines = cx.rows(
        "SELECT * FROM quote_lines WHERE quote_id = ?1 ORDER BY id",
        [head.n("id")],
    )?;
    let sum = total(&head, &lines)?;
    Ok(Some(Quote { head, lines, sum }))
}

/// Lines nobody asked for are kept but not counted: no order can be made of them.
fn total(head: &Row, rows: &[Row]) -> Out<Sum> {
    let counted = rows
        .iter()
        .filter(|l| l.o("line_id").is_some() && has_price(l));
    let amounts: Vec<i64> = counted
        .map(|l| sums::line(l, head.s("currency")))
        .collect::<Out<_>>()?;
    sums::sum(head, sums::add(amounts)?)
}

pub fn rates(cx: &Cx, request: i64) -> Out<HashMap<String, Row>> {
    let rows = cx.rows("SELECT * FROM rates WHERE quote_request_id = ?1", [request])?;
    Ok(rows
        .into_iter()
        .map(|r| (r.s("currency").to_string(), r))
        .collect())
}

pub fn suppliers_of(cx: &Cx, request: i64) -> Out<Vec<Row>> {
    let sql = "SELECT a.*, s.name, s.contact, s.currency FROM asked a JOIN suppliers s ON s.id = a.supplier_id WHERE a.quote_request_id = ?1 ORDER BY a.seq, a.id";
    cx.rows(sql, [request])
}

pub fn supplier_view(row: &Row) -> Value {
    json!({ "id": row.v("supplier_id"), "name": row.v("name"), "contact": row.v("contact"), "currency": row.v("currency") })
}

fn asked_view(cx: &Cx, doc: &Row, a: &Row, lines: usize, rates: &HashMap<String, Row>) -> Rpc {
    let found = quote(cx, a.n("id"), 0)?;
    let waits = doc.s("state") == "sent" && matches!(a.s("state"), "none" | "seen");
    let order = cx.rows(&format!("SELECT id, number FROM orders WHERE asked_id = ?1 AND state IN {LIVE} ORDER BY id DESC LIMIT 1"), [a.n("id")])?;
    let sum = found.as_ref().map(|q| {
        let rate = rates.get(q.head.s("currency"));
        sums::view(
            &q.head,
            &q.sum,
            doc.s("base"),
            rate.map(|r| r.n("rate")),
            rate.and_then(|r| r.d("date")),
        )
    });
    Ok(
        json!({ "id": a.v("id"), "supplier": supplier_view(a), "state": a.v("state"), "state_on": a.v("state_on"),
        "late_days": if waits { clock::late(doc.d("reply_by"), cx.today) } else { 0 }, "decline_reason": a.v("decline_reason"),
        "decline_note": a.v("decline_note"), "hidden": a.on("hidden"), "missing": found.as_ref().map_or(0, |q| lines - q.priced().count().min(lines)),
        "days": found.as_ref().and_then(Quote::days), "expired": found.as_ref().is_some_and(|q| q.expired(&cx.day)), "sum": sum,
        "ver": found.as_ref().map(|q| q.head.v("ver")), "old": cx.count("SELECT count(*) FROM quotes WHERE asked_id = ?1 AND old > 0", [a.n("id")])?,
        "order": order.into_iter().next().map(|o| o.0) }),
    )
}

pub fn get(cx: &Cx, request: i64) -> Rpc {
    let row = cx.need("quote_requests", request)?;
    let case = cx.need("cases", row.n("case_id"))?;
    let rows = lines::of(cx, &lines::QUOTE, request)?;
    let rates = rates(cx, request)?;
    let asked: Vec<Value> = suppliers_of(cx, request)?
        .iter()
        .map(|a| asked_view(cx, &row, a, rows.len(), &rates))
        .collect::<Out<_>>()?;
    let open = case.d("closed_on").is_none();
    let (draft, sent) = (
        open && row.s("state") == "draft",
        open && row.s("state") == "sent",
    );
    let quoted = asked
        .iter()
        .any(|a| matches!(a["state"].as_str(), Some("quoted" | "lost")));
    let from = match row.o("request_id") {
        Some(r) => cx
            .row("requests", r)?
            .map(|r| json!({ "id": r.v("id"), "number": r.v("number") })),
        None => None,
    };
    let mut out = Value::Object(fields::view(SPEC, &row));
    for key in ["id", "ver", "number", "state", "sent_on"] {
        out[key] = row.v(key);
    }
    out["ship"] = cx.ship(case.n("ship_id"))?;
    out["sample"] = json!(case.on("sample"));
    out["request"] = json!(from);
    out["case"] = cases::case(cx, case.n("id"))?;
    out["files"] = lines::files(cx, "quote_request", request)?;
    out["papers"] = lines::papers(cx, &lines::QUOTE, request, &rows)?;
    out["lines"] = rows.iter().map(lines::item).collect();
    out["asked"] = json!(asked);
    out["can"] = json!({ "edit": draft, "delete": draft, "send": draft, "compare": quoted && row.s("state") != "draft", "finish": sent, "copy": true });
    Ok(out)
}

fn write_suppliers(cx: &Cx, request: i64, wanted: &[i64]) -> Out<()> {
    let now = suppliers_of(cx, request)?;
    for a in now.iter().filter(|a| !wanted.contains(&a.n("supplier_id"))) {
        if cx.count(
            "SELECT count(*) FROM quotes WHERE asked_id = ?1",
            [a.n("id")],
        )? > 0
        {
            return Err(fault("error.has_quote", json!({ "name": a.s("name") })));
        }
        cx.run("DELETE FROM asked WHERE id = ?1", [a.n("id")])?;
    }
    for (i, supplier) in wanted.iter().enumerate() {
        cx.need("suppliers", *supplier)?;
        cx.run(
            "INSERT INTO asked (quote_request_id, supplier_id, seq) VALUES (?1, ?2, ?3) ON CONFLICT (quote_request_id, supplier_id) DO UPDATE SET seq = excluded.seq",
            (request, supplier, i as i64 + 1),
        )?;
    }
    Ok(())
}

fn wanted(args: &Value) -> Out<Option<Vec<i64>>> {
    let Some(given) = args["suppliers"].as_array() else {
        return Ok(None);
    };
    let mut out: Vec<i64> = vec![];
    for id in given.iter().filter_map(Value::as_i64) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    if out.len() > SUPPLIERS_TOP {
        Err(fault("bad.suppliers_many", json!({ "n": SUPPLIERS_TOP })))
    } else {
        Ok(Some(out))
    }
}

fn names(cx: &Cx, ids: &[i64]) -> Out<String> {
    let all: Vec<String> = ids
        .iter()
        .map(|id| {
            Ok(cx
                .row("suppliers", *id)?
                .map(|r| r.s("name").to_string())
                .unwrap_or_default())
        })
        .collect::<Out<_>>()?;
    Ok(all.join(", "))
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let now = match fields::find(cx, "quote_requests", args, |r| r.s("state") != "done")? {
        Found::Stop(v) => return Ok(v),
        Found::New => return create(cx, args),
        Found::Here(row) => row,
    };
    let f = &args["fields"];
    let case = cases::open_case(cx, &now)?;
    let request = now.n("id");
    let old = lines::of(cx, &lines::QUOTE, request)?;
    let mut mine = now.clone();
    fields::merge(cx, SPEC, f, &mut mine)?;
    if mine.s("base").is_empty() {
        return Err(user("bad.base"));
    }
    if let Some(n) = own_number(cx, QUOTE, f, Some(request))? {
        mine.put("number", n);
    }
    fields::check_stay(&mine)?;
    let ship = opt_id(f, "ship_id").unwrap_or(case.n("ship_id"));
    let mut rows = match args["lines"].as_array() {
        Some(given) => lines::read(cx, &lines::QUOTE, given, &old)?,
        None => old.clone(),
    };
    if let (Some(given), Some(r)) = (args["lines"].as_array(), now.o("request_id")) {
        requests::note_origin(cx, given, &mut rows, r, false)?;
    }
    let mut differ = fields::differences(cx, SPEC, &now, &mine);
    differ.extend(fields::differ(
        "number",
        now.s("number").into(),
        mine.s("number").into(),
    ));
    differ.extend(ship_differs(cx, case.n("ship_id"), ship)?);
    differ.extend(lines::differ(&lines::QUOTE, &old, &rows));
    // The suppliers have it already: only a note and further suppliers can still be added.
    if now.s("state") != "draft" && differ.iter().any(|d| d["field"] != "memo") {
        return Ok(json!({ "locked": { "state": now.v("state") } }));
    }
    let wanted = wanted(args)?;
    if let Some(w) = &wanted {
        let asked: Vec<i64> = suppliers_of(cx, request)?
            .iter()
            .map(|a| a.n("supplier_id"))
            .collect();
        differ.extend(fields::differ(
            "suppliers",
            names(cx, &asked)?,
            names(cx, w)?,
        ));
    }
    if let Some(stop) = fields::conflict(args, &now, differ) {
        return Ok(stop);
    }
    cases::move_ship(cx, &case, ship)?;
    if now.s("base") != mine.s("base") {
        cx.run("DELETE FROM rates WHERE quote_request_id = ?1", [request])?;
    }
    if let Some(w) = &wanted {
        if w.is_empty() && now.s("state") != "draft" {
            return Err(user("error.no_suppliers"));
        }
        write_suppliers(cx, request, w)?;
    }
    cx.set(
        "quote_requests",
        request,
        Value::Object(mine.without(&["id", "ver"]).0),
    )?;
    if now.s("state") == "draft" {
        lines::write(cx, &lines::QUOTE, request, &rows)?;
    }
    get(cx, request)
}

fn create(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["fields"];
    let from = opt_id(f, "request_id")
        .map(|r| requests::approved(cx, r))
        .transpose()?;
    let mut row = match &from {
        Some(r) => r.only(&["title", "needed"]),
        None => Row::default(),
    };
    row.put("base", cx.base()?);
    let mut rows = match (args["lines"].as_array(), &from) {
        (Some(given), _) => lines::read(cx, &lines::QUOTE, given, &[])?,
        (None, Some(r)) => lines::of(cx, &lines::REQUEST, r.n("id"))?
            .iter()
            .map(|l| {
                let mut line = l.only(lines::COLUMNS);
                line.put("request_line_id", l.v("id"));
                line
            })
            .collect(),
        (None, None) => vec![],
    };
    if let (Some(given), Some(r)) = (args["lines"].as_array(), &from) {
        requests::note_origin(cx, given, &mut rows, r.n("id"), true)?;
    }
    fields::merge(cx, SPEC, f, &mut row)?;
    if row.s("base").is_empty() {
        return Err(user("bad.base"));
    }
    fields::check_stay(&row)?;
    let case = match &from {
        Some(r) => cases::open_case(cx, r)?.n("id"),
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
    let own = own_number(cx, QUOTE, f, None)?;
    let request = insert(cx, case, from.map(|r| r.n("id")), own, row, &rows)?;
    write_suppliers(cx, request, &wanted(args)?.unwrap_or_default())?;
    get(cx, request)
}

fn insert(
    cx: &Cx,
    case: i64,
    from: Option<i64>,
    own: Option<String>,
    mut row: Row,
    rows: &[Row],
) -> Out<i64> {
    let number = match own {
        Some(n) => {
            cx.run(
                "UPDATE cases SET quote_requests = quote_requests + 1 WHERE id = ?1",
                [case],
            )?;
            n
        }
        None => cases::number(cx, QUOTE, case)?,
    };
    row.put("case_id", case);
    row.put("request_id", from);
    row.put("number", number);
    row.put("sample", cx.need("cases", case)?.v("sample"));
    let request = cx.insert("quote_requests", &row)?;
    lines::write(cx, &lines::QUOTE, request, rows)?;
    Ok(request)
}

pub fn send(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    let row = cx.need("quote_requests", request)?;
    if row.s("state") == "draft" {
        cases::open_case(cx, &row)?;
        let rows = lines::of(cx, &lines::QUOTE, request)?;
        if rows.is_empty() {
            return Err(user("error.no_lines"));
        }
        if suppliers_of(cx, request)?.is_empty() {
            return Err(user("error.no_suppliers"));
        }
        if lines::papers(cx, &lines::QUOTE, request, &rows)?["block"] == true {
            return Err(user("error.papers"));
        }
        cx.set(
            "quote_requests",
            request,
            json!({ "state": "sent", "sent_on": cx.day }),
        )?;
    }
    get(cx, request)
}

pub fn finish(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    let row = cx.need("quote_requests", request)?;
    if row.s("state") != "done" {
        cases::open_case(cx, &row)?;
        if row.s("state") != "sent" {
            return Err(wrong_state(cx, "quote_request_state", &row));
        }
        cx.set("quote_requests", request, json!({ "state": "done" }))?;
    }
    get(cx, request)
}

/// Another quote request of the same case, for lines that have to change after it was sent.
pub fn copy(cx: &Cx, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    let old = cx.need("quote_requests", request)?;
    let case = cases::open_case(cx, &old)?;
    let mut row = old.only(&[
        "title",
        "needed",
        "port",
        "eta",
        "etd",
        "terms",
        "terms_place",
        "memo",
        "base",
    ]);
    row.put("date", cx.day.clone());
    let rows: Vec<Row> = lines::of(cx, &lines::QUOTE, request)?
        .iter()
        .map(|l| {
            let mut line = l.only(lines::COLUMNS);
            line.put("request_line_id", l.v("request_line_id"));
            line
        })
        .collect();
    let new = insert(cx, case.n("id"), old.o("request_id"), None, row, &rows)?;
    let suppliers: Vec<i64> = suppliers_of(cx, request)?
        .iter()
        .map(|a| a.n("supplier_id"))
        .collect();
    write_suppliers(cx, new, &suppliers)?;
    get(cx, new)
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let row = cx.need("quote_requests", id(args, "id")?)?;
    cases::open_case(cx, &row)?;
    if row.s("state") != "draft" {
        return Err(user("error.not_draft"));
    }
    let at = row.n("id");
    let parts = ["quote_request_lines", "asked", "rates"].map(|t| (t, "quote_request_id", at));
    let parts: Vec<undo::Part> = std::iter::once(("quote_requests", "id", at))
        .chain(parts)
        .collect();
    undo::delete(
        cx,
        &format!("quotes/{at}"),
        &parts,
        Some(("quote_request", at)),
        Value::Null,
    )
}

/// The supplier asked and its quote request, which has to be out.
fn asked_of(cx: &Cx, asked: i64) -> Out<(Row, Row)> {
    let a = cx.need("asked", asked)?;
    let doc = cx.need("quote_requests", a.n("quote_request_id"))?;
    cases::open_case(cx, &doc)?;
    Ok((a, doc))
}

fn check_sent(cx: &Cx, doc: &Row) -> Out<()> {
    match doc.s("state") {
        "sent" => Ok(()),
        "draft" => Err(user("error.not_sent")),
        _ => Err(wrong_state(cx, "quote_request_state", doc)),
    }
}

pub fn mark(cx: &Cx, args: &Value) -> Rpc {
    let (a, doc) = asked_of(cx, id(args, "id")?)?;
    check_sent(cx, &doc)?;
    let state = s(args, "state");
    let (mut reason, mut note) = (String::new(), String::new());
    if state == "declined" {
        reason = fields::code(cx, "decline_reason", &args["reason"], DECLINES)?;
        note = fields::text(cx, "decline_note", &args["note"], 500)?;
        check_decline(&reason, &note)?;
    } else if !matches!(state.as_str(), "none" | "seen") {
        return Err(user("bad.asked_state"));
    }
    let has_quote = cx.count(
        "SELECT count(*) FROM quotes WHERE asked_id = ?1 AND old = 0",
        [a.n("id")],
    )? > 0;
    let state = if state != "declined" && has_quote {
        "quoted"
    } else {
        state.as_str()
    };
    let row = json!({ "state": state, "decline_reason": reason, "decline_note": note, "state_on": cx.day });
    cx.update("asked", a.n("id"), &Row::of(row))?;
    get(cx, doc.n("id"))
}

pub fn check_decline(reason: &str, note: &str) -> Out<()> {
    match reason {
        "" => Err(user("bad.decline")),
        "other" if note.is_empty() => Err(user("bad.decline_note")),
        _ => Ok(()),
    }
}

/// `Quoted`: a line that was asked for with what the supplier wrote, or one nobody asked for.
fn quoted(line: Option<&Row>, q: Option<&Row>, currency: &str) -> Rpc {
    let empty = Row::default();
    let (l, a) = (line.unwrap_or(&empty), q.unwrap_or(&empty));
    let mut out = Value::Object(fields::view(LINE, a));
    let either = |key: &str| {
        if a.s(key).is_empty() {
            l.v(key)
        } else {
            a.v(key)
        }
    };
    out["line_id"] = l.v("id");
    out["no"] = l.v("no");
    out["name"] = either("name");
    out["number"] = json!(either("number").as_str().unwrap_or_default());
    out["unit"] = either("unit");
    out["qty"] = a.o("qty").or(l.o("qty")).map_or(Value::Null, num::qty);
    out["asked_qty"] = l.o("qty").map_or(Value::Null, num::qty);
    out["asked_unit"] = l.v("unit");
    out["asked_number"] = l.v("number");
    if q.is_none() {
        out["quality"] = json!("unknown");
        for key in ["memo", "declined", "decline_note"] {
            out[key] = json!("");
        }
    }
    out["amount"] = if has_price(a) {
        num::money(sums::line(a, currency)?, currency)
    } else {
        Value::Null
    };
    out["was"] = json!(a.j("was").as_array().cloned().unwrap_or_default());
    Ok(out)
}

pub fn get_quote(cx: &Cx, args: &Value) -> Rpc {
    let a = cx.need("asked", id(args, "id")?)?;
    let doc = cx.need("quote_requests", a.n("quote_request_id"))?;
    let supplier = suppliers_of(cx, doc.n("id"))?
        .into_iter()
        .find(|s| s.n("id") == a.n("id"))
        .unwrap_or_default();
    let old = args["old"].as_i64().unwrap_or(0);
    let found = quote(cx, a.n("id"), old)?;
    if found.is_none() && old > 0 {
        return Err(crate::books::cx::gone());
    }
    let mut head = Row::default();
    let currency = if supplier.s("currency").is_empty() {
        doc.s("base")
    } else {
        supplier.s("currency")
    };
    fields::merge(cx, HEAD, &json!({}), &mut head)?;
    fields::merge(cx, MONEY, &json!({ "currency": currency }), &mut head)?;
    let (head, rows, sum) = match found {
        Some(q) => (q.head, q.lines, q.sum),
        None => (head, vec![], Sum::default()),
    };
    let rates = rates(cx, doc.n("id"))?;
    let rate = rates.get(head.s("currency"));
    let mut out = Value::Object(fields::view(HEAD, &head));
    out["asked_id"] = a.v("id");
    out["ver"] = head.v("ver");
    out["supplier"] = supplier_view(&supplier);
    out["date"] = head.v("date");
    out["sum"] = sums::view(
        &head,
        &sum,
        doc.s("base"),
        rate.map(|r| r.n("rate")),
        rate.and_then(|r| r.d("date")),
    );
    let asked = lines::of(cx, &lines::QUOTE, doc.n("id"))?;
    let of = |id: i64| rows.iter().find(|r| r.o("line_id") == Some(id));
    out["lines"] = json!(
        asked
            .iter()
            .map(|l| quoted(Some(l), of(l.n("id")), head.s("currency")))
            .collect::<Out<Vec<_>>>()?
    );
    let extra = rows.iter().filter(|r| r.o("line_id").is_none());
    out["extra_lines"] = json!(
        extra
            .map(|r| quoted(None, Some(r), head.s("currency")))
            .collect::<Out<Vec<_>>>()?
    );
    Ok(out)
}

/// What the supplier wrote for one line, with the marks of what it changed.
fn read_line(
    cx: &Cx,
    v: &Value,
    asked: &HashMap<i64, Row>,
    before: &HashMap<i64, Row>,
) -> Out<Option<Row>> {
    let line = opt_id(v, "line_id").and_then(|id| asked.get(&id));
    let old = line.and_then(|l| before.get(&l.n("id")));
    let mut row = old.cloned().unwrap_or_default();
    fields::merge(cx, LINE, v, &mut row)?;
    let first = Row::default();
    let l = line.unwrap_or(&first);
    let qty = fields::qty(cx, "qty", v.get("qty").unwrap_or(&Value::Null))?
        .or(row.o("qty"))
        .or(l.o("qty"));
    let mut unit = fields::text(cx, "unit", &v["unit"], 10)?;
    if unit.is_empty() {
        unit = if row.s("unit").is_empty() {
            l.s("unit").into()
        } else {
            row.s("unit").into()
        };
    }
    let declined = !row.s("declined").is_empty();
    if declined {
        check_decline(row.s("declined"), row.s("decline_note"))?;
        row.put("price", Value::Null);
    }
    if line.is_none() && row.s("name").is_empty() {
        return Ok(None);
    }
    if row.o("price").is_some() {
        lines::check_price(&row)?;
        if qty.unwrap_or(0) == 0 {
            return Err(user("bad.qty"));
        }
    } else if row.o("discount").is_some() || row.o("discount_pct").is_some() {
        row.put("discount", Value::Null);
        row.put("discount_pct", Value::Null);
    }
    row.put("qty", qty.unwrap_or(0));
    row.put("unit", unit);
    row.put("line_id", l.o("id"));
    let mut was = vec![];
    if line.is_some() && has_price(&row) {
        let marks = old.map(|o| o.j("was")).unwrap_or_default();
        for field in ["qty", "unit", "number", "name"] {
            let same = if field == "qty" {
                row.v(field) == l.v(field)
            } else {
                row.s(field).is_empty() || row.s(field) == l.s(field)
            };
            if same {
                continue;
            }
            let from = if field == "qty" {
                num::qty(l.n("qty"))
            } else {
                l.v(field)
            };
            let unchanged = old.is_some_and(|o| o.v(field) == row.v(field));
            let on = marks
                .as_array()
                .into_iter()
                .flatten()
                .find(|m| m["field"] == field && unchanged)
                .map_or(json!(cx.day), |m| m["on"].clone());
            was.push(json!({ "field": field, "from": from, "on": on }));
        }
    }
    row.put("was", json!(was).to_string());
    Ok(Some(row))
}

pub fn save_quote(cx: &Cx, args: &Value) -> Rpc {
    let Some(a) = cx.row("asked", id(args, "id")?)? else {
        return Ok(json!({ "gone": true }));
    };
    let doc = cx.need("quote_requests", a.n("quote_request_id"))?;
    cases::open_case(cx, &doc)?;
    if doc.s("state") == "done" {
        return Ok(json!({ "locked": { "state": "done" } }));
    }
    check_sent(cx, &doc)?;
    let now = quote(cx, a.n("id"), 0)?;
    let again = args["again"] == true;
    let start = now.as_ref().filter(|_| !again);
    let mut head = start.map(|q| q.head.clone()).unwrap_or_default();
    let f = &args["fields"];
    fields::merge(cx, MONEY, f, &mut head)?;
    if head.s("currency").is_empty() {
        return Err(user("bad.no_currency"));
    }
    fields::merge(cx, HEAD, f, &mut head)?;
    let asked: HashMap<i64, Row> = lines::of(cx, &lines::QUOTE, doc.n("id"))?
        .into_iter()
        .map(|l| (l.n("id"), l))
        .collect();
    let before: HashMap<i64, Row> = start
        .iter()
        .flat_map(|q| &q.lines)
        .filter_map(|l| Some((l.o("line_id")?, l.clone())))
        .collect();
    let mut rows = vec![];
    for (i, v) in items(args, "lines")
        .iter()
        .chain(items(args, "extra_lines"))
        .enumerate()
    {
        rows.extend(lines::at(cx, i + 1, read_line(cx, v, &asked, &before))?);
    }
    if args.get("lines").is_none()
        && let Some(q) = start
    {
        rows.extend(q.lines.clone());
    }
    if rows.len() > 2 * lines::TOP {
        return Err(fault("bad.lines_many", json!({ "n": lines::TOP })));
    }
    let mut seen = vec![];
    for id in rows.iter().filter_map(|r| r.o("line_id")) {
        if seen.contains(&id) {
            return Err(user("bad.line_twice"));
        }
        seen.push(id);
    }
    if !rows
        .iter()
        .any(|r| r.o("line_id").is_some() && (has_price(r) || !r.s("declined").is_empty()))
    {
        return Err(user("error.quote_empty"));
    }
    total(&head, &rows)?;
    if let Some(q) = &now {
        // Without a version this is a first quote, and somebody was faster.
        let ver = if args.get("ver").is_some_and(Value::is_null) {
            json!(0)
        } else {
            args["ver"].clone()
        };
        let mut differ = fields::differences(cx, MONEY, &q.head, &head);
        differ.extend(fields::differences(cx, HEAD, &q.head, &head));
        differ.extend(quote_lines_differ(&q.lines, &rows));
        if let Some(stop) = fields::conflict(&json!({ "ver": ver }), &q.head, differ) {
            return Ok(stop);
        }
    }
    let quote = match (&now, again) {
        (Some(q), false) => {
            cx.set(
                "quotes",
                q.head.n("id"),
                Value::Object(head.without(&["id", "ver"]).0),
            )?;
            let keep: Vec<i64> = rows.iter().filter_map(|r| r.o("id")).collect();
            cx.run("DELETE FROM quote_lines WHERE quote_id = ?1 AND id NOT IN (SELECT value FROM json_each(?2))", (q.head.n("id"), json!(keep).to_string()))?;
            q.head.n("id")
        }
        _ => {
            cx.run(
                "UPDATE quotes SET old = old + 1 WHERE asked_id = ?1",
                [a.n("id")],
            )?;
            head.put("asked_id", a.n("id"));
            head.put("date", cx.day.clone());
            cx.insert("quotes", &head)?
        }
    };
    for r in rows {
        let old = r.o("id");
        let mut row = r.without(&["id"]);
        row.put("quote_id", quote);
        match old {
            Some(id) => cx.update("quote_lines", id, &row)?,
            None => _ = cx.insert("quote_lines", &row)?,
        }
    }
    let state =
        json!({ "state": "quoted", "state_on": cx.day, "decline_reason": "", "decline_note": "" });
    cx.update("asked", a.n("id"), &Row::of(state))?;
    get(cx, doc.n("id"))
}

fn quote_lines_differ(now: &[Row], mine: &[Row]) -> Option<Value> {
    let words = |rows: &[Row]| {
        let one = |r: &Row| {
            let price = r
                .o("price")
                .map_or(String::new(), |p| num::text(p.into(), num::PRICE));
            let mut parts = vec![
                num::text(r.n("qty").into(), num::QTY),
                r.s("unit").to_string(),
                "×".into(),
                price,
            ];
            parts.extend(
                r.o("discount")
                    .map(|d| format!("-{}", num::text(d.into(), num::PRICE))),
            );
            parts.extend(
                r.o("discount_pct")
                    .map(|d| format!("-{}%", num::text(d.into(), num::PCT))),
            );
            parts.extend(r.o("days").map(|d| format!("({d})")));
            parts.join(" ")
        };
        let mut all: Vec<(i64, String)> = rows.iter().map(|r| (r.n("line_id"), one(r))).collect();
        all.sort();
        all.into_iter().map(|x| x.1).collect::<Vec<_>>().join(", ")
    };
    fields::differ("lines", words(now), words(mine))
}

pub fn set_rate(cx: &Cx, args: &Value) -> Rpc {
    let doc = cx.need("quote_requests", id(args, "id")?)?;
    cases::open_case(cx, &doc)?;
    let currency = fields::currency(cx, "currency", &args["currency"])?;
    if currency.is_empty() || currency == doc.s("base") {
        return Err(user("bad.rate_currency"));
    }
    let rate = fields::number(cx, "rate", &args["rate"], num::RATE, num::RATE_TOP)?
        .filter(|n| *n > 0)
        .ok_or_else(|| user("bad.rate"))?;
    cx.run(
        "INSERT INTO rates (quote_request_id, currency, rate, date, by_hand) VALUES (?1, ?2, ?3, ?4, 1)
        ON CONFLICT (quote_request_id, currency) DO UPDATE SET rate = excluded.rate, date = excluded.date, by_hand = 1",
        (doc.n("id"), &currency, rate, &cx.day),
    )?;
    Ok(json!({ "rates": rates_view(cx, doc.n("id"))? }))
}

/// Every currency of the quotes besides the base, with its rate or null.
pub fn rates_view(cx: &Cx, request: i64) -> Out<Vec<Value>> {
    let sql = "SELECT currency FROM rates WHERE quote_request_id = ?1 UNION SELECT q.currency FROM quotes q JOIN asked a ON a.id = q.asked_id
        JOIN quote_requests r ON r.id = a.quote_request_id WHERE r.id = ?1 AND q.old = 0 AND q.currency <> r.base ORDER BY 1";
    let known = rates(cx, request)?;
    let rows = cx.rows(sql, [request])?;
    Ok(rows
        .iter()
        .map(|c| match known.get(c.s("currency")) {
            Some(r) => json!({ "currency": r.v("currency"), "rate": num::text(r.n("rate").into(), num::RATE), "date": r.v("date"), "by_hand": r.on("by_hand") }),
            None => json!({ "currency": c.v("currency"), "rate": null, "date": null, "by_hand": false }),
        })
        .collect())
}

pub fn hide(cx: &Cx, args: &Value) -> Rpc {
    let (a, _) = asked_of(cx, id(args, "asked_id")?)?;
    cx.run(
        "UPDATE asked SET hidden = ?2 WHERE id = ?1",
        (a.n("id"), args["hidden"] == true),
    )?;
    Ok(json!({}))
}
