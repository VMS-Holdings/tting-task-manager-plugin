//! The tools that change something, and the cards of what cannot be taken back.
use super::shape::{Kind, ask, bill, check, explain, fields, human, item, many, order, receipt, say_why, steps, vendor};
use crate::cx::Cx;
use crate::edges::{others, read, words};
use crate::undo;
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Asked, Plan, done, tell};

/// Newest changes that come back with a document.
const HISTORY: usize = 5;

/// A document as it is now, for the assistant.
fn answer(cx: &Cx, said: impl Into<String>, mut v: Value) -> Rpc {
    say_why(cx, &mut v);
    human(&mut v, cx.digits()?);
    fn shorten(v: &mut Value) {
        match v {
            Value::Object(o) => o.iter_mut().for_each(|(k, x)| match x {
                Value::Array(all) if k == "history" => all.truncate(HISTORY),
                x => shorten(x),
            }),
            Value::Array(all) => all.iter_mut().for_each(shorten),
            _ => {}
        }
    }
    shorten(&mut v);
    done(said, v)
}

/// Whoever approves has to be named before the order grows past the amount: nothing of the change stays.
fn settled(cx: &Cx, v: Value) -> Rpc {
    if v["needs_approval"] == true {
        let total = words::money("en", &cx.own()?.currency, v["total"].as_i64().unwrap_or(0));
        return Err(tell(format!("This takes the confirmed order to {total}, the amount from which someone has to approve it. Nothing was changed. Ask the user who approves it and send the name as `approver`.")));
    }
    if !v["clash"].is_null() {
        return Err(tell("It was changed in the meantime. Read it again and decide anew."));
    }
    Ok(v)
}

fn act(cx: &Cx, method: &str, a: Value) -> Rpc {
    ask(cx, method, &a).and_then(|v| settled(cx, v))
}

/// Does several steps, and gives one token that takes all of them back.
fn together(cx: &Cx, scopes: impl Fn() -> Out<Vec<undo::Scope>>, work: impl FnOnce() -> Out<()>) -> Out<String> {
    let before = undo::before(cx.c, &scopes()?)?;
    work()?;
    undo::keep(cx.c, before, &scopes()?)
}

fn bill_scopes(cx: &Cx, id: i64) -> Out<Vec<undo::Scope>> {
    let mut all = vec![("bills", "id", id), ("bill_lines", "bill_id", id), ("payments", "bill_id", id)];
    let orders = db::all(cx.c, "SELECT DISTINCT l.order_id FROM bill_lines x JOIN order_lines l ON l.id = x.order_line_id WHERE x.bill_id = ?1", [id], |r| r.get::<_, i64>(0))?;
    all.extend(orders.into_iter().map(|o| ("orders", "id", o)));
    Ok(all)
}

const ORDER_HEAD: &[(&str, &str, Kind)] = &[
    ("vendor_ref", "vendor_ref", Kind::Same), ("deadline", "deadline", Kind::Same), ("arrival", "arrival", Kind::Same), ("ship_to", "ship_to", Kind::Same), ("terms", "terms", Kind::Same), ("buyer", "buyer", Kind::Same),
    ("note", "note", Kind::Same), ("origin", "origin", Kind::Same), ("star", "star", Kind::Same),
];
const LINE: &[(&str, &str, Kind)] = &[
    ("qty", "qty", Kind::Qty), ("price", "price", Kind::Price), ("discount", "discount", Kind::Rate), ("tax", "tax", Kind::Rate), ("arrival", "arrival", Kind::Same), ("name", "name", Kind::Same), ("detail", "body", Kind::Same),
    ("unit", "unit", Kind::Same),
];

/// The setting of one line after another. A price that is null goes back to that of the price list.
fn line_changes(cx: &Cx, method: &str, id: i64, line: &Value, approver: &Value) -> Out<()> {
    let mut all = fields(line, LINE, 0)?;
    if !line["item"].is_null() {
        all.insert("item_id".into(), json!(item(cx, &line["item"])?));
    }
    // The item comes first: it brings a price, which the line may then change.
    let first = all.remove_entry("item_id");
    // A quantity picks its price, a price of its own its discount.
    let rest = ["qty", "price"].iter().filter_map(|k| all.remove_entry(*k)).collect::<Vec<_>>();
    for (field, value) in first.into_iter().chain(rest).chain(all) {
        act(cx, method, json!({ "id": id, "field": field, "value": value, "approver": approver }))?;
    }
    Ok(())
}

fn order_lines(cx: &Cx, id: i64, a: &Value) -> Out<()> {
    let approver = &a["approver"];
    for line in a["lines"].as_array().into_iter().flatten() {
        let own = |line: i64| -> Out<i64> {
            if db::count(cx.c, "SELECT count(*) FROM order_lines WHERE id = ?1 AND order_id = ?2", [line, id])? > 0 { Ok(line) } else { Err(tell(format!("Line {line} is not in this order. purchase_management_orders with `order` gives its lines."))) }
        };
        let before = if line["before"].is_null() { Value::Null } else { json!(own(line["before"].as_i64().unwrap_or(0))?) };
        if let Some(given) = line["line"].as_i64() {
            let of = own(given)?;
            if line["delete"] == true {
                act(cx, "lines.delete", json!({ "id": of, "approver": approver }))?;
                continue;
            }
            line_changes(cx, "lines.set", of, line, approver)?;
            if line.get("before").is_some() {
                act(cx, "lines.move", json!({ "id": of, "before": before, "approver": approver }))?;
            }
            continue;
        }
        let mut new = json!({ "order_id": id, "before": before, "approver": approver });
        for (key, kind) in [("heading", "section"), ("remark", "note")] {
            if line[key].is_string() {
                (new["kind"], new["name"]) = (json!(kind), line[key].clone());
            }
        }
        if new["kind"].is_null() {
            (new["kind"], new["item_id"]) = (json!("item"), json!(item(cx, &line["item"])?));
            if !line["qty"].is_null() {
                new["qty"] = json!(steps(&line["qty"], 3, "qty")?);
            }
        }
        let made = act(cx, "lines.add", new)?["line_id"].as_i64().unwrap_or(0);
        let mut rest = line.clone();
        for k in ["item", "qty", "heading", "remark", "before"] {
            rest.as_object_mut().map(|o| o.remove(k));
        }
        line_changes(cx, "lines.set", made, &rest, approver)?;
    }
    Ok(())
}

fn order_head(cx: &Cx, id: i64, a: &Value) -> Out<()> {
    let head = &a["head"];
    if !head["vendor"].is_null() {
        act(cx, "orders.set", json!({ "id": id, "field": "vendor_id", "value": vendor(cx, &head["vendor"])? }))?;
    }
    for (field, value) in fields(head, ORDER_HEAD, 0)? {
        act(cx, "orders.set", json!({ "id": id, "field": field, "value": value }))?;
    }
    Ok(())
}

fn one_order(cx: &Cx, id: i64, said: &str, token: Option<String>) -> Rpc {
    let mut v = ask(cx, "orders.get", &json!({ "id": id }))?;
    if let Some(token) = token {
        v["undo"] = json!(token);
    }
    answer(cx, format!("{said} Order {}.", v["order"]["number"].as_str().unwrap_or_default()), v)
}

/// Those that refused say why; the others are done.
fn several(cx: &Cx, method: &str, a: &Value, said: &str) -> Rpc {
    let v = act(cx, method, json!({ "ids": many(cx, &a["orders"], "orders", order)? }))?;
    let (did, not) = (v["done"].as_array().map_or(0, Vec::len), v["refused"].as_array().map_or(0, Vec::len));
    let waits = v["order"]["state"] == "approval";
    let more = if waits { " It waits for an approval: its total reaches the amount set for that. The action `approve` needs who approved." } else { "" };
    answer(cx, if not > 0 { format!("{said}: {did}. Refused: {not}, see `refused`.") } else { format!("{said}: {did}.{more}") }, v)
}

fn edit_order(cx: &Cx, action: &str, a: &Value) -> Rpc {
    let of = || order(cx, &a["order"]);
    match action {
        "create" => {
            let v = act(cx, "orders.create", json!({ "vendor_id": vendor(cx, &a["vendor"])? }))?;
            let id = v["order"]["id"].as_i64().unwrap_or(0);
            order_head(cx, id, a)?;
            order_lines(cx, id, a)?;
            // A day of arrival is told to the lines, which have to be there.
            if !a["head"]["arrival"].is_null() {
                act(cx, "orders.set", json!({ "id": id, "field": "arrival", "value": "" }))?;
                act(cx, "orders.set", json!({ "id": id, "field": "arrival", "value": a["head"]["arrival"] }))?;
            }
            one_order(cx, id, "Written as a draft, which is a request for a quote until it is confirmed.", None)
        }
        "change" => {
            let id = of()?;
            if ["head", "lines", "acknowledged"].iter().all(|k| a[*k].is_null()) {
                return Err(tell("Send what is to change: `head`, `lines` or `acknowledged`."));
            }
            let token = together(cx, || undo::of_order(cx.c, id), || {
                order_head(cx, id, a)?;
                order_lines(cx, id, a)?;
                if let Some(on) = a["acknowledged"].as_bool() {
                    act(cx, "orders.ack", json!({ "id": id, "on": on }))?;
                }
                Ok(())
            })?;
            one_order(cx, id, "Changed.", Some(token))
        }
        "put_suggested" => {
            let v = act(cx, "catalog.add_all", json!({ "order_id": of()?, "basis": a["basis"], "days": a["days"], "pct": a["percent"] }))?;
            answer(cx, format!("{} items have the suggested quantity now. Items without a suggestion were taken out.", v["n"]), v)
        }
        "note" => note(cx, "order", of()?, a),
        "copy" => several(cx, "orders.copy", a, "Copied as new drafts, see `made`"),
        "send" => several(cx, "orders.sent", a, "Marked as sent to the vendor"),
        "confirm" => several(cx, "orders.confirm", a, "Confirmed"),
        "cancel" => several(cx, "orders.cancel", a, "Cancelled"),
        "reopen" => several(cx, "orders.reopen", a, "Drafts again"),
        "delete" => several(cx, "orders.delete", a, "Deleted for good"),
        "order_short" => {
            let mut args = json!({ "days": a["days"], "items": null });
            if a["days"].is_null() {
                args["days"] = json!(crate::start::need_days(cx)?);
            }
            if let Some(items) = a["items"].as_array().filter(|i| !i.is_empty()) {
                let one = |i: &Value| -> Rpc {
                    let mut row = json!({ "item_id": item(cx, &i["item"])? });
                    if !i["qty"].is_null() {
                        row["qty"] = json!(steps(&i["qty"], 3, "qty")?);
                    }
                    Ok(row)
                };
                args["items"] = Value::Array(items.iter().map(one).collect::<Out<_>>()?);
            }
            let v = act(cx, "need.order", args)?;
            answer(cx, format!("{} items went into drafts, one for each vendor. {} have no vendor and were left out.", v["n"], v["no_vendor"]), v)
        }
        "lock" | "unlock" => {
            let id = of()?;
            act(cx, "orders.lock", json!({ "id": id, "on": action == "lock" }))?;
            one_order(cx, id, if action == "lock" { "Locked." } else { "Unlocked." }, None)
        }
        "approve" => {
            let id = of()?;
            act(cx, "orders.approve", json!({ "id": id, "by": a["by"] }))?;
            one_order(cx, id, "Approved and confirmed.", None)
        }
        "reject" => {
            let id = of()?;
            act(cx, "orders.reject", json!({ "id": id, "why": s(a, "reason") }))?;
            one_order(cx, id, "Sent back to a draft.", None)
        }
        "merge" => {
            let v = act(cx, "orders.merge", json!({ "ids": many(cx, &a["orders"], "orders", order)? }))?;
            answer(cx, "Merged. `into` holds everything now, `gone` are cancelled.", v)
        }
        _ => take_back(cx, a),
    }
}

fn note(cx: &Cx, doc: &str, id: i64, a: &Value) -> Rpc {
    answer(cx, "The note is in the history.", act(cx, "note.add", json!({ "doc": doc, "id": id, "text": a["text"] }))?)
}

fn take_back(cx: &Cx, a: &Value) -> Rpc {
    act(cx, "undo", json!({ "token": a["token"] }))?;
    done("Taken back.", json!({}))
}

fn edit_rule(cx: &Cx, action: &str, a: &Value) -> Rpc {
    let id = item(cx, &a["item"])?;
    if action == "snooze" {
        let v = act(cx, "rules.snooze", json!({ "item_id": id, "until": a["until"] }))?;
        return answer(cx, "The item is not named as short until that day.", v);
    }
    let names = [("min", "min", Kind::Qty), ("max", "max", Kind::Qty), ("multiple", "multiple", Kind::Qty), ("auto", "auto", Kind::Same), ("basis", "basis", Kind::Same), ("percent", "pct", Kind::Same), ("daily", "daily", Kind::Qty), ("min_days", "min_days", Kind::Same), ("gap_days", "gap_days", Kind::Same)];
    let mut args = fields(&a["rule"], &names, 0)?;
    if args.is_empty() {
        return Err(tell("Send `rule` with what is to be set, such as {\"min\": 10, \"max\": 24}."));
    }
    args.insert("item_id".into(), json!(id));
    answer(cx, "The rule is set. `qty` is what to order now.", act(cx, "rules.set", Value::Object(args))?)
}

fn one_receipt(cx: &Cx, id: i64, said: &str, token: Option<String>) -> Rpc {
    let mut v = ask(cx, "receipts.get", &json!({ "id": id }))?;
    if let Some(token) = token {
        v["undo"] = json!(token);
    }
    answer(cx, format!("{said} Receipt {}.", v["receipt"]["number"].as_str().unwrap_or_default()), v)
}

fn complete(cx: &Cx, a: &Value, rest: &str) -> Rpc {
    let id = receipt(cx, &a["receipt"])?;
    let mut args = json!({ "id": id });
    if !a["day"].is_null() {
        args["day"] = a["day"].clone();
    }
    let short = act(cx, "receipts.complete", args.clone())?;
    let mut v = if short["short"].is_array() {
        args["rest"] = json!(rest);
        let mut v = act(cx, if rest == "close" { "receipts.close" } else { "receipts.complete" }, args)?;
        v["still_missing"] = short["short"].clone();
        v
    } else {
        short
    };
    let next = v["next"]["number"].as_str().map(String::from);
    let said = match (&next, v["still_missing"].is_array()) {
        (Some(next), _) => format!("Completed. What is in `still_missing` is expected with the new receipt {next}."),
        (None, true) => "Completed. What is in `still_missing` is not expected any more.".to_string(),
        _ => "Completed: everything came.".to_string(),
    };
    if v["still_missing"].is_null() {
        v["still_missing"] = json!([]);
    }
    answer(cx, said, v)
}

/// The lines of a return, by the line of the receipt or by the item.
fn back_lines(cx: &Cx, id: i64, a: &Value) -> Out<Vec<Value>> {
    let lines = receipt_lines(cx, id)?;
    a["lines"].as_array().into_iter().flatten().map(|l| {
        let line = pick_line(cx, &lines, l)?;
        Ok(json!({ "order_line_id": line["order_line_id"], "qty": steps(&l["qty"], 3, "qty")?, "name": line["name"], "unit": line["unit"] }))
    }).collect()
}

fn receipt_lines(cx: &Cx, id: i64) -> Out<Vec<Value>> {
    Ok(ask(cx, "receipts.get", &json!({ "id": id }))?["receipt"]["lines"].as_array().cloned().unwrap_or_default())
}

fn pick_line<'a>(cx: &Cx, lines: &'a [Value], l: &Value) -> Out<&'a Value> {
    let found = if l["line"].is_null() {
        let id = item(cx, &l["item"])?;
        lines.iter().find(|x| x["item_id"] == id)
    } else {
        lines.iter().find(|x| x["id"] == l["line"])
    };
    found.ok_or_else(|| tell(format!("There is no such line in this receipt. Its lines: {}", lines.iter().map(|x| format!("{} ({})", x["id"], x["name"].as_str().unwrap_or_default())).collect::<Vec<_>>().join(", "))))
}

fn edit_receipt(cx: &Cx, action: &str, a: &Value) -> Rpc {
    let of = || receipt(cx, &a["receipt"]);
    match action {
        "change" => {
            let id = of()?;
            let on: i64 = cx.c.query_row("SELECT order_id FROM receipts WHERE id = ?1", [id], |r| r.get(0))?;
            let token = together(cx, || undo::of_order(cx.c, on), || {
                for (from, field) in [("due", "due"), ("received_day", "done_day"), ("all", "all")] {
                    if !a[from].is_null() {
                        act(cx, "receipts.set", json!({ "id": id, "field": field, "value": a[from] }))?;
                    }
                }
                let lines = receipt_lines(cx, id)?;
                for l in a["lines"].as_array().into_iter().flatten() {
                    act(cx, "receipts.line", json!({ "id": pick_line(cx, &lines, l)?["id"], "field": "qty", "value": steps(&l["qty"], 3, "qty")? }))?;
                }
                Ok(())
            })?;
            one_receipt(cx, id, "Changed. The stock follows when it is completed.", Some(token))
        }
        "note" => note(cx, "receipt", of()?, a),
        "complete" => complete(cx, a, "later"),
        "complete_and_close" => complete(cx, a, "close"),
        "return" => {
            let id = of()?;
            let mut args = json!({ "id": id, "lines": back_lines(cx, id, a)?, "reason": s(a, "reason"), "again": a["again"] == true });
            if !a["day"].is_null() {
                args["day"] = a["day"].clone();
            }
            answer(cx, "The goods are written as sent back.", act(cx, "receipts.return", args)?)
        }
        _ => take_back(cx, a),
    }
}

fn one_bill(cx: &Cx, id: i64, said: &str, token: Option<String>) -> Rpc {
    let mut v = ask(cx, "bills.get", &json!({ "id": id }))?;
    if let Some(token) = token {
        v["undo"] = json!(token);
    }
    answer(cx, format!("{said} Bill {}.", if v["bill"]["number"] == "" { v["bill"]["id"].to_string() } else { s(&v["bill"], "number") }), v)
}

fn bill_line(cx: &Cx, line: &Value) -> Out<Map<String, Value>> {
    let mut new = fields(line, LINE, 0)?;
    new.remove("arrival");
    new.remove("body");
    if !line["item"].is_null() {
        new.insert("item_id".into(), json!(item(cx, &line["item"])?));
    }
    if !line["order_line"].is_null() {
        new.insert("order_line_id".into(), line["order_line"].clone());
    }
    Ok(new)
}

const BILL_HEAD: &[(&str, &str, Kind)] = &[("vendor_ref", "vendor_ref", Kind::Same), ("day", "day", Kind::Same), ("terms", "terms", Kind::Same), ("due", "due", Kind::Same), ("note", "note", Kind::Same)];

fn edit_bill(cx: &Cx, action: &str, a: &Value) -> Rpc {
    let of = || bill(cx, &a["bill"]);
    let digits = cx.digits()?;
    match action {
        "create" if !a["orders"].is_null() => {
            let v = act(cx, "bills.from_orders", json!({ "ids": many(cx, &a["orders"], "orders", order)? }))?;
            answer(cx, "Drafts with what came and is on no bill yet, one for each vendor. `skipped` have nothing to bill.", v)
        }
        "create" => {
            let mut args = fields(&a["head"], BILL_HEAD, digits)?;
            args.remove("terms");
            args.insert("vendor_id".into(), json!(vendor(cx, &a["vendor"])?));
            if !a["text"].is_null() {
                args.insert("source".into(), a["text"].clone());
            }
            if !a["total_on_paper"].is_null() {
                args.insert("read_total".into(), json!(steps(&a["total_on_paper"], digits, "total_on_paper")?));
            }
            let lines = a["lines"].as_array().into_iter().flatten().map(|l| bill_line(cx, l).map(Value::Object)).collect::<Out<Vec<_>>>()?;
            args.insert("lines".into(), json!(lines));
            let id = act(cx, "bills.create", Value::Object(args))?["bill"]["id"].as_i64().unwrap_or(0);
            if !a["head"]["terms"].is_null() {
                act(cx, "bills.set", json!({ "id": id, "field": "terms", "value": a["head"]["terms"] }))?;
            }
            one_bill(cx, id, "Written as a draft. It counts once it is posted.", None)
        }
        "change" => {
            let id = of()?;
            if a["head"].is_null() && a["lines"].is_null() {
                return Err(tell("Send what is to change: `head` or `lines`."));
            }
            let token = together(cx, || bill_scopes(cx, id), || {
                if !a["head"]["vendor"].is_null() {
                    act(cx, "bills.set", json!({ "id": id, "field": "vendor_id", "value": vendor(cx, &a["head"]["vendor"])? }))?;
                }
                for (field, value) in fields(&a["head"], BILL_HEAD, digits)? {
                    act(cx, "bills.set", json!({ "id": id, "field": field, "value": value }))?;
                }
                for l in a["lines"].as_array().into_iter().flatten() {
                    let Some(line) = l["line"].as_i64() else {
                        let mut new = bill_line(cx, l)?;
                        new.insert("bill_id".into(), json!(id));
                        act(cx, "bills.line_add", Value::Object(new))?;
                        continue;
                    };
                    if db::count(cx.c, "SELECT count(*) FROM bill_lines WHERE id = ?1 AND bill_id = ?2", [line, id])? == 0 {
                        return Err(tell(format!("Line {line} is not on this bill. purchase_management_bills with `bill` gives its lines.")));
                    }
                    if l["delete"] == true {
                        act(cx, "bills.line_delete", json!({ "id": line }))?;
                    } else {
                        let mut l = l.clone();
                        ["arrival", "detail"].iter().for_each(|k| drop(l.as_object_mut().map(|o| o.remove(*k))));
                        line_changes(cx, "bills.line_set", line, &l, &Value::Null)?;
                    }
                }
                // The tax holds for the lines as they are now.
                for t in a["head"]["taxes"].as_array().into_iter().flatten() {
                    let tax = if t["tax"].is_null() { Value::Null } else { json!(steps(&t["tax"], digits, "tax")?) };
                    act(cx, "bills.set", json!({ "id": id, "field": "tax_own", "value": { "rate": steps(&t["rate"], 2, "rate")?, "tax": tax } }))?;
                }
                Ok(())
            })?;
            one_bill(cx, id, "Changed.", Some(token))
        }
        "note" => note(cx, "bill", of()?, a),
        "match" | "unmatch" => {
            let id = of()?;
            let on_bill = |line: &Value| db::count(cx.c, "SELECT count(*) FROM bill_lines WHERE id = ?1 AND bill_id = ?2", [line.as_i64(), Some(id)]);
            let pairs = a[if action == "match" { "pairs" } else { "bill_lines" }].as_array().filter(|p| !p.is_empty()).ok_or_else(|| tell("Send `pairs`, or `bill_lines` for `unmatch`. purchase_management_bills with `to_match` gives both sides."))?;
            for p in pairs {
                let line = if action == "match" { &p["bill_line"] } else { p };
                if on_bill(line)? == 0 {
                    return Err(tell(format!("Line {line} is not on this bill.")));
                }
                if action == "match" {
                    act(cx, "bills.join", json!({ "bill_line_id": line, "order_line_id": p["order_line"] }))?;
                } else {
                    act(cx, "bills.part", json!({ "bill_line_id": line }))?;
                }
            }
            one_bill(cx, id, if action == "match" { "The lines belong together now." } else { "The lines are for no order now." }, None)
        }
        "post" => {
            let id = of()?;
            let v = act(cx, "bills.post", json!({ "id": id, "force": a["force"] == true }))?;
            if !v["twin"].is_null() {
                let twin = Some(s(&v["twin"], "number")).filter(|n| !n.is_empty()).unwrap_or_else(|| v["twin"]["id"].to_string());
                return Err(tell(format!("The bill {twin} of this vendor has the same `vendor_ref`, so this may be the same bill twice. Nothing was posted. Ask the user, and send `force`: true when it is another one.")));
            }
            one_bill(cx, id, "Posted: it is owed now.", None)
        }
        "reopen" | "cancel" => {
            let id = of()?;
            let v = act(cx, &format!("bills.{action}"), json!({ "id": id }))?;
            one_bill(cx, id, if action == "reopen" { "A draft again. It keeps its number." } else { "Cancelled." }, v["undo"].as_str().map(String::from))
        }
        "delete" => {
            act(cx, "bills.delete", json!({ "id": of()? }))?;
            done("Deleted for good.", json!({}))
        }
        _ => take_back(cx, a),
    }
}

fn payment(cx: &Cx, a: &Value) -> Out<(i64, i64)> {
    let id = a["payment"].as_i64().unwrap_or(0);
    db::one(cx.c, "SELECT id, bill_id FROM payments WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| tell(format!("There is no payment with the id {id}. purchase_management_payments finds them.")))
}

fn edit_payment(cx: &Cx, action: &str, a: &Value) -> Rpc {
    let digits = cx.digits()?;
    let mut args = fields(a, &[("amount", "amount", Kind::Amount), ("day", "day", Kind::Same), ("method", "method", Kind::Same), ("note", "note", Kind::Same)], digits)?;
    args.retain(|_, v| !v.is_null());
    match action {
        "add" => {
            let id = bill(cx, &a["bill"])?;
            args.insert("bill_id".into(), json!(id));
            if args.get("amount").is_none() {
                let left: i64 = cx.c.query_row("SELECT abs(total - paid) FROM bills WHERE id = ?1", [id], |r| r.get(0))?;
                args.insert("amount".into(), json!(left));
            }
            let v = act(cx, "payments.add", Value::Object(args))?;
            one_bill(cx, id, "The payment is written down. No money was sent.", v["undo"].as_str().map(String::from))
        }
        "undo" => take_back(cx, a),
        _ => {
            let (id, of) = payment(cx, a)?;
            args.insert("id".into(), json!(id));
            let v = act(cx, if action == "change" { "payments.set" } else { "payments.delete" }, Value::Object(args))?;
            one_bill(cx, of, if action == "change" { "The payment is changed." } else { "The payment is deleted." }, v["undo"].as_str().map(String::from))
        }
    }
}

const VENDOR: &[(&str, &str, Kind)] = &[
    ("name", "name", Kind::Same), ("contact", "contact", Kind::Same), ("email", "email", Kind::Same), ("phone", "phone", Kind::Same), ("address", "address", Kind::Same), ("tax_id", "tax_id", Kind::Same), ("terms", "terms", Kind::Same),
    ("remind", "remind", Kind::Same), ("remind_days", "remind_days", Kind::Same), ("note", "note", Kind::Same),
];
const ITEM: &[(&str, &str, Kind)] = &[
    ("name", "name", Kind::Same), ("code", "code", Kind::Same), ("category", "category", Kind::Same), ("unit", "unit", Kind::Same), ("cost", "cost", Kind::Price), ("tax_percent", "tax", Kind::Rate), ("billing", "billing", Kind::Same), ("order_text", "order_text", Kind::Same),
];

/// `vendors` or `items`: hidden, shown or deleted, all of them or none.
fn each(cx: &Cx, group: &str, action: &str, ids: Vec<i64>) -> Rpc {
    for id in &ids {
        act(cx, &format!("{group}.{}", if action == "delete" { "delete" } else { "hide" }), json!({ "id": id, "on": action == "hide" }))?;
    }
    let said = match action {
        "delete" => "Deleted for good",
        "hide" => "Hidden: they are not offered any more",
        _ => "Shown again",
    };
    done(format!("{said}: {}.", ids.len()), json!({ "ids": ids }))
}

fn edit_vendor(cx: &Cx, action: &str, a: &Value) -> Rpc {
    if !matches!(action, "add" | "change") {
        return each(cx, "vendors", action, many(cx, &a["vendors"], "vendors", vendor)?);
    }
    let mut args = fields(&a["fields"], VENDOR, 0)?;
    if action == "change" {
        args.insert("id".into(), json!(vendor(cx, &a["vendor"])?));
    }
    let v = act(cx, "vendors.save", Value::Object(args))?;
    let suggest = &a["fields"]["suggest"];
    if suggest.is_object() {
        act(cx, "catalog.keep", json!({ "vendor_id": v["vendor"]["id"], "basis": suggest["basis"], "days": suggest["days"], "pct": suggest["percent"] }))?;
    }
    let said = if v["twin"] == true { "Saved. Another vendor has the same name." } else { "Saved." };
    answer(cx, said, json!({ "vendor": ask(cx, "vendors.get", &json!({ "id": v["vendor"]["id"] }))?["vendor"] }))
}

fn edit_item(cx: &Cx, action: &str, a: &Value) -> Rpc {
    match action {
        "add" | "change" => {
            let mut args = fields(&a["fields"], ITEM, 0)?;
            if let Some(v) = a["fields"].get("vendor") {
                args.insert("vendor_id".into(), if v.is_null() { Value::Null } else { json!(vendor(cx, v)?) });
            }
            if action == "change" {
                args.insert("id".into(), json!(item(cx, &a["item"])?));
            }
            let v = act(cx, "items.save", Value::Object(args))?;
            answer(cx, if v["twin"] == true { "Saved. Another item has the same name." } else { "Saved. Documents written before keep the old name, unit and tax." }, v)
        }
        "take_from_inventory" => {
            let rows: Vec<Value> = a["inventory_ids"].as_array().into_iter().flatten().map(|id| json!({ "other_id": id, "with_price": a["with_price"] == true })).collect();
            let v = others::take(cx, &json!({ "rows": rows })).map_err(|e| explain(cx, e))?;
            done(format!("Taken over: {}.", v["n"]), v)
        }
        _ => each(cx, "items", action, many(cx, &a["items"], "items", item)?),
    }
}

fn price_id(cx: &Cx, a: &Value) -> Out<i64> {
    let id = a["price_id"].as_i64().unwrap_or(0);
    if db::count(cx.c, "SELECT count(*) FROM prices WHERE id = ?1", [id])? > 0 { Ok(id) } else { Err(tell(format!("There is no price with the id {id}. purchase_management_prices gives them."))) }
}

fn edit_price(cx: &Cx, action: &str, a: &Value) -> Rpc {
    if action == "delete" {
        act(cx, "prices.delete", json!({ "id": price_id(cx, a)? }))?;
        return done("Deleted for good.", json!({}));
    }
    let names = [("vendor_code", "vendor_code", Kind::Same), ("min_qty", "min_qty", Kind::Qty), ("price", "price", Kind::Price), ("discount", "discount", Kind::Rate), ("lead_days", "lead_days", Kind::Same), ("from_day", "from_day", Kind::Same), ("to_day", "to_day", Kind::Same)];
    let mut args = fields(&a["fields"], &names, 0)?;
    if action == "change" {
        args.insert("id".into(), json!(price_id(cx, a)?));
    } else {
        args.insert("vendor_id".into(), json!(vendor(cx, &a["vendor"])?));
        args.insert("item_id".into(), json!(item(cx, &a["item"])?));
        if args.get("price").is_none() {
            return Err(tell("Send `fields.price`: what one costs."));
        }
    }
    answer(cx, "Saved. Orders written before keep their price.", act(cx, "prices.save", Value::Object(args))?)
}

fn movement(cx: &Cx, a: &Value) -> Out<i64> {
    let id = a["movement"].as_i64().unwrap_or(0);
    if db::count(cx.c, "SELECT count(*) FROM moves WHERE id = ?1", [id])? > 0 { Ok(id) } else { Err(tell(format!("There is no movement with the id {id}. purchase_management_stock gives them."))) }
}

fn edit_stock(cx: &Cx, action: &str, a: &Value) -> Rpc {
    match action {
        "use" => {
            let one = |r: &Value| -> Rpc { Ok(json!({ "item_id": item(cx, &r["item"])?, "day": if r["day"].is_null() { json!(cx.day()) } else { r["day"].clone() }, "qty": steps(&r["qty"], 3, "qty")?, "note": s(r, "note") })) };
            let rows = a["used"].as_array().into_iter().flatten().map(one).collect::<Out<Vec<_>>>()?;
            let v = act(cx, "stock.use", json!({ "rows": rows }))?;
            answer(cx, format!("Written as used: {} rows. A day to come counts as planned use.", v["n"]), v)
        }
        "count" => {
            let id = item(cx, &a["item"])?;
            let v = act(cx, "stock.count", json!({ "item_id": id, "qty": steps(&a["qty"], 3, "qty")?, "day": s(a, "day"), "note": s(a, "note") }))?;
            answer(cx, if v["move"].is_null() { "The stock was this already." } else { "The stock is set to what was counted. The difference is in the movements." }, json!({ "movement": v["move"], "stock": v["was"] }).as_object().map_or(Value::Null, |o| json!({ "movement": o["movement"], "before": o["stock"] })))
        }
        "change" => {
            let mut args = fields(a, &[("day", "day", Kind::Same), ("qty", "qty", Kind::Qty), ("note", "note", Kind::Same)], 0)?;
            args.insert("id".into(), json!(movement(cx, a)?));
            answer(cx, "Changed.", act(cx, "stock.set", Value::Object(args))?)
        }
        "delete" => {
            let v = act(cx, "stock.delete", json!({ "id": movement(cx, a)? }))?;
            answer(cx, "Deleted.", v)
        }
        _ => take_back(cx, a),
    }
}

fn edit_settings(cx: &Cx, a: &Value) -> Rpc {
    // First of all: an amount is meant in the new currency, which may have other decimals.
    let currency = &a["settings"]["currency"];
    if !currency.is_null() {
        act(cx, "settings.set", json!({ "key": "currency", "value": currency }))?;
    }
    let names = [
        ("company", "company", Kind::Same), ("address", "address", Kind::Same), ("phone", "phone", Kind::Same), ("tax_id", "tax_id", Kind::Same), ("ship_to", "ship_to", Kind::Same), ("me", "me", Kind::Same),
        ("tax_percent", "tax", Kind::Rate), ("approve_from", "approve_from", Kind::Amount), ("lock", "lock", Kind::Same), ("notify", "notify", Kind::Same),
    ];
    let all = fields(&a["settings"], &names, cx.digits()?)?;
    if all.is_empty() && currency.is_null() {
        return Err(tell("Send `settings` with what is to change."));
    }
    for (key, value) in all {
        act(cx, "settings.set", json!({ "key": key, "value": value }))?;
    }
    let mut own = crate::start::own_json(&cx.own()?);
    own["tax_percent"] = super::shape::dec(own["tax"].take().as_i64().unwrap_or(0), 2);
    own.as_object_mut().map(|o| o.remove("tax"));
    answer(cx, "The settings are changed.", own)
}

fn edit_reading(cx: &Cx, action: &str, a: &Value) -> Rpc {
    let id = a["reading"].as_i64().unwrap_or(0);
    read::get(cx, id).map_err(|_| tell(format!("There is no reading with the id {id}. purchase_management_read_text without arguments lists them.")))?;
    let out = match action {
        "stop" => read::stop(cx, id),
        "drop" => read::drop_it(cx, id),
        _ => read::save_in(cx, &json!({ "id": id, "approver": a["approver"] })).and_then(|v| settled(cx, v)),
    }
    .map_err(|e| explain(cx, e))?;
    answer(cx, match action { "stop" => "Stopped.", "drop" => "Dropped.", _ => "Saved. A bill and orders are drafts, a delivery note is in its receipt and waits to be completed. `not_in_note` are goods the note does not name: they count as not come, tell the user." }, out)
}

fn work(cx: &Cx, tool: &str, action: &str, a: &Value) -> Rpc {
    if tool != "purchase_management_edit_settings" && tool != "purchase_management_sample" {
        cx.fix_currency()?;
    }
    match tool.strip_prefix("purchase_management_").unwrap_or(tool) {
        "edit_order" => edit_order(cx, action, a),
        "edit_rule" => edit_rule(cx, action, a),
        "edit_receipt" => edit_receipt(cx, action, a),
        "edit_bill" => edit_bill(cx, action, a),
        "edit_payment" => edit_payment(cx, action, a),
        "edit_vendor" => edit_vendor(cx, action, a),
        "edit_item" => edit_item(cx, action, a),
        "edit_price" => edit_price(cx, action, a),
        "edit_stock" => edit_stock(cx, action, a),
        "edit_settings" => edit_settings(cx, a),
        "edit_reading" => edit_reading(cx, action, a),
        "sample" if action == "load" => {
            let v = act(cx, "sample.load", json!({}))?;
            done(if v["added"] == true { "The sample is in: a made-up coffee shop. Its rows have `sample`: true." } else { "The sample is in already." }, v)
        }
        "sample" => {
            act(cx, "sample.clear", json!({}))?;
            done("The sample is gone. What the user wrote is as it was.", json!({}))
        }
        _ => Err(tell(format!("unknown tool: {tool}"))),
    }
}

/// What a card shows, and everything the work would touch.
struct Card {
    title: String,
    rows: Vec<(String, String)>,
    touches: String,
}

struct Writer<'a> {
    asked: &'a Asked<'a>,
    cx: Cx<'a>,
    currency: String,
}

impl Writer<'_> {
    fn t(&self, key: &str) -> String {
        self.asked.t(key, &[])
    }
    fn money(&self, n: &Value) -> String {
        words::money(self.asked.lang, &self.currency, n.as_i64().unwrap_or(0))
    }
    fn qty(&self, n: &Value, unit: &Value) -> String {
        format!("{} {}", words::qty_in(self.asked.lang, n.as_i64().unwrap_or(0)), unit.as_str().unwrap_or_default()).trim().to_string()
    }
    fn day(&self, d: &Value) -> String {
        words::day(self.asked.lang, d.as_str().unwrap_or_default())
    }
    fn row(&self, key: &str, value: impl Into<String>) -> (String, String) {
        (self.t(&format!("card.{key}")), value.into())
    }
    fn number_of(&self, b: &Value) -> String {
        if b["number"] == "" { self.t("bill_state.draft") } else { s(b, "number") }
    }

    fn card(&self, title: &str, rows: Vec<(String, String)>, touches: &Value) -> Card {
        Card { title: self.t(&format!("card.{title}")), rows, touches: touches.to_string() }
    }
}

/// The card of an action that asks. What it says is read from the documents as they are now.
fn card(w: &Writer) -> Out<Card> {
    let (cx, a) = (&w.cx, w.asked.args);
    let get = |method: &str, id: i64, key: &str| -> Rpc { Ok(ask(cx, method, &json!({ "id": id }))?[key].take()) };
    let kind = w.asked.tool.strip_prefix("purchase_management_").unwrap_or_default();
    Ok(match (kind, w.asked.action) {
        ("edit_order", "delete") => {
            let all = many(cx, &a["orders"], "orders", order)?.into_iter().map(|id| get("orders.get", id, "order")).collect::<Out<Vec<_>>>()?;
            // One that cannot be deleted is told now and not after the approval.
            if let Some(o) = all.iter().find(|o| !o["can"]["delete"].is_null()) {
                return Err(tell(format!("{} cannot be deleted. {}", s(o, "number"), explain(cx, Fault(0, s(&o["can"], "delete"))).1)));
            }
            let rows = all.iter().map(|o| (s(o, "number"), format!("{} · {}", s(o, "vendor"), w.money(&o["total"])))).collect();
            w.card("delete_orders", rows, &json!(all))
        }
        ("edit_order", "approve") => {
            let o = get("orders.get", order(cx, &a["order"])?, "order")?;
            if o["state"] != "approval" {
                return Err(tell("The order does not wait for an approval. Read its `state` first."));
            }
            let by = s(a, "by");
            if by.is_empty() {
                return Err(tell("Send `by`: the name of who approved it. Ask the user."));
            }
            w.card("approve", vec![w.row("order", s(&o, "number")), w.row("vendor", s(&o, "vendor")), w.row("total", w.money(&o["total"])), w.row("approved_by", by)], &o)
        }
        ("edit_order", "merge") => {
            let ids = many(cx, &a["orders"], "orders", order)?;
            let plan = ask(cx, "orders.merge_plan", &json!({ "ids": ids }))?;
            let numbers = |v: &Value| v.as_array().into_iter().flatten().map(|o| s(o, "number")).collect::<Vec<_>>().join(", ");
            let groups = plan["groups"].as_array().filter(|g| !g.is_empty()).ok_or_else(|| tell("There is nothing to merge. Send two or more requests of the same vendor that are not confirmed."))?;
            let mut rows = vec![];
            for g in groups {
                rows.extend([w.row("vendor", s(g, "vendor")), w.row("merge_into", s(&g["into"], "number")), w.row("merge_gone", numbers(&g["gone"]))]);
            }
            if plan["left"].as_array().is_some_and(|l| !l.is_empty()) {
                rows.push(w.row("merge_left", numbers(&plan["left"])));
            }
            let docs = ids.iter().map(|id| get("orders.get", *id, "order")).collect::<Out<Vec<_>>>()?;
            w.card("merge", rows, &json!(docs))
        }
        ("edit_receipt", "complete_and_close") => {
            let r = get("receipts.get", receipt(cx, &a["receipt"])?, "receipt")?;
            if r["state"] != "open" {
                return Err(explain(cx, Fault(0, "error.receipt_done".into())));
            }
            let lines = || r["lines"].as_array().into_iter().flatten();
            let text = |n: &dyn Fn(&Value) -> i64| lines().filter(|l| n(l) > 0).map(|l| format!("{} {}", s(l, "name"), w.qty(&json!(n(l)), &l["unit"]))).collect::<Vec<_>>().join("\n");
            let came = text(&|l| l["qty"].as_i64().unwrap_or(0));
            let missing = text(&|l| l["due_qty"].as_i64().unwrap_or(0) - l["qty"].as_i64().unwrap_or(0));
            if came.is_empty() {
                return Err(explain(cx, Fault(0, "error.receive_nothing".into())));
            }
            if missing.is_empty() {
                return Err(tell("Everything came, so nothing is left to give up. Use the action `complete`."));
            }
            w.card("close", vec![w.row("receipt", s(&r, "number")), w.row("vendor", s(&r, "vendor")), w.row("came", came), w.row("not_coming", missing)], &r)
        }
        ("edit_receipt", "return") => {
            let id = receipt(cx, &a["receipt"])?;
            let r = get("receipts.get", id, "receipt")?;
            let back = back_lines(cx, id, a)?;
            if back.iter().all(|l| l["qty"].as_i64().unwrap_or(0) <= 0) {
                return Err(explain(cx, Fault(0, "error.return_nothing".into())));
            }
            let lines = back.iter().filter(|l| l["qty"] != 0).map(|l| format!("{} {}", s(l, "name"), w.qty(&l["qty"], &l["unit"]))).collect::<Vec<_>>().join("\n");
            let mut rows = vec![w.row("receipt", s(&r, "number")), w.row("vendor", s(&r, "vendor")), w.row("back", lines)];
            if !s(a, "reason").is_empty() {
                rows.push(w.row("reason", s(a, "reason")));
            }
            rows.push(w.row("after", w.t(if a["again"] == true { "card.again" } else { "card.less" })));
            rows.push(w.row("day", w.day(&if a["day"].is_null() { json!(cx.day()) } else { a["day"].clone() })));
            w.card("return", rows, &r)
        }
        ("edit_bill", "delete") => {
            let b = get("bills.get", bill(cx, &a["bill"])?, "bill")?;
            if let Some(why) = b["can"]["delete"].as_str() {
                return Err(explain(cx, Fault(0, why.into())));
            }
            w.card("delete_bill", vec![w.row("bill", w.number_of(&b)), w.row("vendor", s(&b, "vendor")), w.row("total", w.money(&b["total"]))], &b)
        }
        ("edit_payment", _) => {
            let (id, of) = payment(cx, a)?;
            let b = get("bills.get", of, "bill")?;
            let p = b["payments"].as_array().into_iter().flatten().find(|p| p["id"] == id).cloned().unwrap_or_default();
            w.card("delete_payment", vec![w.row("bill", w.number_of(&b)), w.row("vendor", s(&b, "vendor")), w.row("amount", w.money(&p["amount"])), w.row("day", w.day(&p["day"])), w.row("method", w.t(&format!("method.{}", s(&p, "method"))))], &b)
        }
        ("edit_vendor", _) => names(w, "vendors", "delete_vendors", many(cx, &a["vendors"], "vendors", vendor)?)?,
        ("edit_item", _) => names(w, "items", "delete_items", many(cx, &a["items"], "items", item)?)?,
        ("edit_price", _) => {
            let id = price_id(cx, a)?;
            let (vendor, name, unit, min, price): (String, String, String, i64, i64) = cx.c.query_row("SELECT v.name, i.name, i.unit, p.min_qty, p.price FROM prices p JOIN vendors v ON v.id = p.vendor_id JOIN items i ON i.id = p.item_id WHERE p.id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?;
            let shown = words::price_in(w.asked.lang, price, cx.digits()?);
            w.card("delete_price", vec![w.row("vendor", &vendor), w.row("item", &name), w.row("min_qty", w.qty(&json!(min), &json!(unit))), w.row("price", shown)], &json!([id, vendor, name, min, price]))
        }
        ("edit_stock", _) => {
            let id = movement(cx, a)?;
            let (name, unit, day, qty, kind): (String, String, String, i64, String) = cx.c.query_row("SELECT i.name, i.unit, m.day, m.qty, m.kind FROM moves m JOIN items i ON i.id = m.item_id WHERE m.id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            if matches!(kind.as_str(), "receipt" | "return") {
                return Err(explain(cx, Fault(0, "error.move_fixed".into())));
            }
            w.card("delete_move", vec![w.row("item", &name), w.row("day", w.day(&json!(day))), w.row("change", w.qty(&json!(qty), &json!(unit))), w.row("kind", w.t(&format!("card.kind_{kind}")))], &json!([id, name, day, qty, kind]))
        }
        ("sample", _) => {
            let n = |table: &str| db::count(cx.c, &format!("SELECT count(*) FROM {table} WHERE sample = 1"), []);
            let counts = [("vendors", n("vendors")?), ("items", n("items")?), ("orders", n("orders")?), ("receipts", n("receipts")?), ("bills", n("bills")?)];
            let rows = counts.iter().map(|(k, n)| w.row(k, n.to_string())).collect();
            let last: i64 = cx.c.query_row("SELECT (SELECT coalesce(sum(rev), 0) FROM orders WHERE sample = 1) + (SELECT coalesce(sum(rev), 0) FROM bills WHERE sample = 1)", [], |r| r.get(0))?;
            w.card("clear_sample", rows, &json!([counts.map(|c| c.1), last]))
        }
        (tool, action) => return Err(tell(format!("`{action}` of {tool} has no card"))),
    })
}

/// Vendors or items that go, with what goes along with each.
fn names(w: &Writer, table: &str, title: &str, ids: Vec<i64>) -> Out<Card> {
    let cx = &w.cx;
    let (column, used) = if table == "vendors" { ("vendor_id", "error.vendor_used") } else { ("item_id", "error.item_used") };
    let (mut rows, mut touches) = (vec![], vec![]);
    for id in ids {
        let name: String = cx.c.query_row(&format!("SELECT name FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?;
        let n = |sql: String| db::count(cx.c, &sql, [id]);
        let in_use = if table == "vendors" { n("SELECT (SELECT count(*) FROM orders WHERE vendor_id = ?1) + (SELECT count(*) FROM bills WHERE vendor_id = ?1)".into())? } else { n("SELECT (SELECT count(*) FROM order_lines WHERE item_id = ?1) + (SELECT count(*) FROM bill_lines WHERE item_id = ?1)".into())? };
        if in_use > 0 {
            return Err(tell(format!("{name}: {}", explain(cx, Fault(0, used.into())).1)));
        }
        let prices = n(format!("SELECT count(*) FROM prices WHERE {column} = ?1"))?;
        let moves = if table == "items" { n("SELECT count(*) FROM moves WHERE item_id = ?1".into())? } else { 0 };
        let mut along = vec![w.asked.t("card.with_prices", &[("n", prices.to_string())])];
        if table == "items" {
            along.push(w.asked.t("card.with_moves", &[("n", moves.to_string())]));
        }
        rows.push((name.clone(), along.join(" · ")));
        touches.push(json!([id, name, prices, moves]));
    }
    Ok(w.card(title, rows, &json!(touches)))
}

pub fn plan(asked: &Asked) -> Out<Plan> {
    let edit = super::EDITS.iter().find(|e| e.name == asked.tool).ok_or_else(|| tell(format!("unknown tool: {}", asked.tool)))?;
    let act = edit.acts.iter().find(|x| x.name == asked.action).ok_or_else(|| tell(format!("unknown action: {}", asked.action)))?;
    // Only what this action knows: another field may be meant for something that would then not happen.
    let props = (edit.props)();
    let mut own: Map<String, Value> = act.needs.iter().map(|k| (k.to_string(), props[*k].clone())).collect();
    own.insert("action".into(), json!({}));
    check(&json!({ "type": "object", "properties": own }), asked.args, "")?;
    let env = asked.app.env();
    let (tool, action, args) = (asked.tool.to_string(), act.name, asked.args.clone());
    let run = move |c: &Connection| work(&Cx::new(c, &env, "ai"), &tool, action, &args);
    if !act.asks {
        return Ok(Plan::quiet(run));
    }
    let env = asked.app.env();
    let cx = Cx::new(asked.db, &env, "ai");
    let currency = cx.own()?.currency;
    let card = card(&Writer { asked, cx, currency })?;
    Ok(Plan::card(card.title, card.rows, &card.touches, run))
}
