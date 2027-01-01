//! Options to extend the period and to buy the ship.
use crate::doc::{find, rows, text};
use crate::num::frac;
use crate::period::{self, exercise, span, take_back};
use crate::save::{By, at_once};
use crate::store::{self, All, Rec};
use crate::{check, clock};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

/// What exercising would change, before anybody presses for it.
pub fn look(r: &Rec, id: &str) -> Out<Value> {
    let row = find(&r.doc, "extensions", id).ok_or_else(|| user("error.row_gone"))?;
    let was = span(&r.doc);
    let locked = r.doc["period"]["first_lock"] == true || r.doc["period"]["last_lock"] == true;
    let none = |why: &str| {
        json!({ "can": false, "why": why, "cuts": [], "adds": null, "first": clock::wide(was.first), "last": clock::wide(was.last), "first_was": clock::wide(was.first), "last_was": clock::wide(was.last), "locked": locked })
    };
    if matches!(r.status.as_str(), "redelivered" | "cancelled") {
        return Ok(none("error.option_over"));
    }
    let doc = match exercise(&r.doc, id, "") {
        Ok(doc) => doc,
        Err(why) => return Ok(none(why)),
    };
    let now = span(&doc);
    let (before, after) = (period::hire(&r.doc, &was), period::hire(&doc, &now));
    let cuts: Vec<Value> = before
        .iter()
        .filter_map(|b| after.iter().find(|a| a.id == b.id && a.to < b.to).map(|a| json!({ "id": b.id, "from": clock::show(b.from), "to": clock::show(b.to), "new_to": clock::show(a.to) })))
        .collect();
    let adds = after.iter().find(|a| before.iter().all(|b| b.id != a.id));
    let bad = check::all(&r.kind, &doc, r.template.is_none());
    Ok(json!({
        "can": bad.is_empty(), "why": (!bad.is_empty()).then_some("bad.overlap"), "cuts": cuts,
        "adds": adds.map(|a| json!({ "from": clock::show(a.from), "to": clock::show(a.to), "rate": row["rate"], "unit": row["rate_unit"] })),
        "first": clock::wide(now.first), "last": clock::wide(now.last), "first_was": clock::wide(was.first), "last_was": clock::wide(was.last), "locked": locked,
    }))
}

pub fn set(c: &Connection, id: i64, args: &Value, by: &By) -> Rpc {
    let r = store::alive(c, id)?;
    let state = args["state"].as_str().filter(|s| ["open", "used", "declined"].contains(s)).ok_or_else(|| user("error.failed"))?;
    let told = match &args["told"] {
        Value::String(s) => Some(clock::day(s).map(clock::show_day).ok_or_else(|| user("bad.date"))?),
        _ => None,
    };
    let told = told.unwrap_or_else(|| clock::show_day(clock::today()));
    let (list, row) = match (args["ext"].as_str(), args["buy"].as_str()) {
        (Some(id), _) => ("extensions", id),
        (_, Some(id)) => ("purchases", id),
        _ => return Err(user("error.failed")),
    };
    let was = find(&r.doc, list, row).ok_or_else(|| user("error.row_gone"))?;
    let before = text(was, "state").to_string();
    let undo = json!({ "method": "option.set", "args": { "id": id, (if list == "extensions" { "ext" } else { "buy" }): row, "state": before, "told": was["told"] } });
    if before == state {
        return crate::save::with_undo(c, id, undo);
    }
    let plain = |doc: &Value| {
        let mut doc = doc.clone();
        for x in doc[list].as_array_mut().into_iter().flatten().filter(|x| x["id"] == *row) {
            x["state"] = json!(state);
            x["told"] = if state == "open" { Value::Null } else { json!(told) };
        }
        doc
    };
    let doc = if list == "purchases" {
        plain(&r.doc)
    } else {
        if state == "used" && r.status == "redelivered" {
            return Err(user("error.option_over"));
        }
        let mut doc = r.doc.clone();
        if before == "used" {
            let start = period::options(&doc, span(&doc).start).into_iter().find(|x| x.id == row).and_then(|x| x.start);
            let paid = store::marks(c, id)?.iter().any(|m| clock::at(&m.kept["to"]).zip(start).is_some_and(|(to, start)| to > start));
            if paid {
                return Err(user("error.option_paid"));
            }
            doc = take_back(&doc, row).map_err(user)?;
        }
        if state == "used" { exercise(&doc, row, &told).map_err(user)? } else { plain(&doc) }
    };
    let word = |s: &str| by.t(&format!("option.{s}"), &[]);
    let notes = [(format!("{list}/{row}/state"), word(&before), word(state))];
    at_once(c, id, by, &notes, undo, |_| Ok(doc))
}

pub fn list(all: &All, state: &str, what: &str, q: &str) -> Value {
    let q = q.trim().to_lowercase();
    let today = clock::today();
    let mut out: Vec<Value> = vec![];
    for r in all.charters().filter(|r| r.kind == "tc" && !r.dead()) {
        let words = format!("{} {} {}", r.no, text(&r.doc, "vessel"), text(&r.doc, "party")).to_lowercase();
        if !words.contains(&q) {
            continue;
        }
        for (kind, list) in [("ext", "extensions"), ("buy", "purchases")] {
            for x in rows(&r.doc, list).iter().filter(|_| what.is_empty() || what == kind) {
                let ext = kind == "ext";
                let only = |key: &str, mine: bool| if mine { x[key].clone() } else { Value::Null };
                out.push(json!({
                    "contract": r.id, "no": r.no, "vessel": r.doc["vessel"], "party": r.doc["party"], "row": x["id"], "what": kind, "n": only("n", ext), "unit": only("unit", ext), "rate": only("rate", ext),
                    "rate_unit": only("rate_unit", ext), "price": only("price", !ext), "currency": if ext { r.doc["currency"].clone() } else { x["currency"].clone() }, "buy": only("what", !ext),
                    "deadline": x["deadline"], "left": clock::date(&x["deadline"]).map(|d| (d - today).num_days()), "told": x["told"], "state": x["state"], "note": x["note"],
                }));
            }
        }
    }
    let count = |s: &str| out.iter().filter(|r| r["state"] == *s).count();
    let counts = json!({ "open": count("open"), "used": count("used"), "declined": count("declined"), "all": out.len() });
    out.retain(|r| matches!(state, "" | "all") || r["state"] == *state);
    out.sort_by_key(|r| (r["deadline"].is_null(), r["deadline"].as_str().unwrap_or_default().to_string()));
    json!({ "rows": out, "counts": counts })
}

/// How long an option is, and for how much: for texts the server writes.
pub fn said(by: impl Fn(&str) -> String, currency: &str, row: &Value) -> String {
    let n = frac(&row["n"]).map(|n| n.text(period::DAYS)).unwrap_or_default();
    let rate = row["rate"].as_str().map_or_else(|| by("turn.rate_open"), |r| format!("{currency} {}", crate::num::comma(r)));
    format!("{} · {rate} / {}", by(&format!("span.{}", text(row, "unit"))).replace("{n}", &n), by(&format!("unit.per_{}", text(row, "rate_unit"))))
}
