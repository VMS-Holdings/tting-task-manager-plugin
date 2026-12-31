//! What terms cannot be stored. The screen puts each text at its field.
use crate::clock;
use crate::doc::{Bad, rows, text, too_many};
use crate::hire::Hire;
use crate::num::{Frac, frac};
use crate::period::{self, hire, span};
use crate::store::rules;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::Value;

/// More than a list takes, or more installments than a charter can have.
pub fn limits(settings: &Value, kind: &str, doc: &Value) -> Out<()> {
    if too_many(kind, doc) {
        return Err(user("error.limit_rows"));
    }
    if kind == "tc" && Hire::new(doc, &span(doc), rules(settings)).too_many {
        return Err(user("error.limit_turns"));
    }
    Ok(())
}

fn ordered(bad: &mut Vec<Bad>, v: &Value, from: &str, to: &str, at: &str) {
    if clock::at(&v[from]).zip(clock::at(&v[to])).is_some_and(|(a, b)| b < a) {
        bad.push(Bad::new(format!("{at}/{to}"), "order"));
    }
}

/// A narrowed laycan that reaches out of the one it was narrowed from. It is stored, and the person is told.
pub fn outside(doc: &Value) -> bool {
    let l = &doc["laycan"];
    let at = |k: &str| clock::at(&l[k]);
    let out = |m: Option<i64>| m.is_some_and(|m| at("from").is_some_and(|a| m < a) || at("to").is_some_and(|b| m > b));
    out(at("narrow_from")) || out(at("narrow_to"))
}

fn length(bad: &mut Vec<Bad>, v: &Value, n: &str, unit: &str, at: &str) {
    let fits = frac(&v[n]).is_none_or(|x| text(v, unit) != "month" || (x == Frac::int(x.floor()) && x <= Frac::int(120)));
    if !fits {
        bad.push(Bad::new(format!("{at}/{n}"), "range"));
    }
}

/// `real`: a charter and not a template, which may leave its ship or cargo open.
pub fn all(kind: &str, doc: &Value, real: bool) -> Vec<Bad> {
    let mut bad = vec![];
    let need = match kind {
        "tc" => ("vessel", "need_vessel"),
        "voyage" => ("cargo", "need_cargo"),
        _ => ("party", "need_party"),
    };
    if real && text(doc, need.0).is_empty() {
        bad.push(Bad::new(need.0, need.1));
    }
    ordered(&mut bad, &doc["laycan"], "from", "to", "laycan");
    ordered(&mut bad, &doc["laycan"], "narrow_from", "narrow_to", "laycan");
    for r in rows(doc, "comms") {
        let at = format!("comms/{}", text(r, "id"));
        ordered(&mut bad, r, "from", "to", &at);
        if period::comm_unit(kind, r) == "pct" && frac(&r["rate"]).is_some_and(|n| n > Frac::int(100)) {
            bad.push(Bad::new(format!("{at}/rate"), "range"));
        }
    }
    if kind == "tc" { time_charter(&mut bad, doc) } else { cargo(&mut bad, kind, doc) }
    bad
}

fn time_charter(bad: &mut Vec<Bad>, doc: &Value) {
    let p = &doc["period"];
    length(bad, p, "min", "min_unit", "period");
    length(bad, p, "max", "max_unit", "period");
    let from = clock::at(&doc["delivery"]["est"]).unwrap_or(0);
    let on = |n: &str, unit: &str| frac(&p[n]).map(|x| if text(p, unit) == "month" { clock::add_months(from, x.floor() as u32) } else { from + period::minutes(x) });
    if on("min", "min_unit").zip(on("max", "max_unit").filter(|m| *m > from)).is_some_and(|(a, b)| b < a) {
        bad.push(Bad::new("period/max", "max_short"));
    }
    if p["first_lock"] == true && p["last_lock"] == true {
        ordered(bad, p, "first", "last", "period");
    }

    let (out, back) = (clock::at(&doc["delivery"]["act"]), clock::at(&doc["redelivery"]["act"]));
    for (at, act) in [("delivery/act", out), ("redelivery/act", back)] {
        if act.is_some_and(|m| m > clock::now()) {
            bad.push(Bad::new(at, "future"));
        }
    }
    if back.is_some() && out.is_none() {
        bad.push(Bad::new("redelivery/act", "need_delivery"));
    }
    let s = span(doc);
    if s.start.zip(s.end).is_some_and(|(a, b)| b <= a) && (s.end_by != Some("est") || s.est_own) {
        bad.push(Bad::new(format!("redelivery/{}", s.end_by.unwrap_or("est")), "order"));
    }

    for (list, from, to, own) in [("hire", "from", "to", true), ("extensions", "start", "end", true), ("extras", "from", "to", false)] {
        for r in rows(doc, list) {
            let kept = !own || (r[format!("own_{from}")] == true && r[format!("own_{to}")] == true);
            if kept {
                ordered(bad, r, from, to, &format!("{list}/{}", text(r, "id")));
            }
        }
    }
    let mut lines = hire(doc, &s);
    lines.retain(|r| r.from < r.to);
    lines.sort_by_key(|r| (r.from, r.to));
    for w in lines.windows(2) {
        if w[1].from < w[0].to {
            bad.push(Bad::new(format!("hire/{}/from", w[1].id), "overlap"));
        }
    }
    for r in rows(doc, "extensions") {
        length(bad, r, "n", "unit", &format!("extensions/{}", text(r, "id")));
    }
    let notices = rows(doc, "notices");
    for (i, r) in notices.iter().enumerate() {
        if !r["days"].is_null() && notices[..i].iter().any(|x| x["at"] == r["at"] && x["days"] == r["days"]) {
            bad.push(Bad::new(format!("notices/{}/days", text(r, "id")), "same_days"));
        }
    }
}

fn cargo(bad: &mut Vec<Bad>, kind: &str, doc: &Value) {
    if text(doc, "tol").starts_with("MNMX") && frac(&doc["min"]).zip(frac(&doc["max"])).is_some_and(|(a, b)| b < a) {
        bad.push(Bad::new("max", "max_short"));
    }
    for list in ["ports", "options"] {
        for r in rows(doc, list).iter().filter(|r| frac(&r["rate"]).is_some_and(Frac::is_zero)) {
            bad.push(Bad::new(format!("{list}/{}/rate", text(r, "id")), "range"));
        }
    }
    if kind == "coa" {
        if clock::date(&doc["start"]).zip(clock::date(&doc["end"])).is_some_and(|(a, b)| b < a) {
            bad.push(Bad::new("end", "order"));
        }
        for r in rows(doc, "noms") {
            if r["start"].as_i64().zip(r["due"].as_i64()).is_some_and(|(a, b)| a > b) {
                bad.push(Bad::new(format!("noms/{}/start", text(r, "id")), "start_late"));
            }
        }
    }
}
