//! What other plugins and assistants may take from the charters, without the sample.
use crate::doc::{rows, text};
use crate::num::frac;
use crate::store::{self, All, Rec};
use crate::{cargo, clock, due, list, period, view};
use plugin_kit::App;
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{done, tell};

const MOST_DAYS: i64 = 366;
const MOST_DATES: usize = 500;

pub fn dates(app: &App, args: &Value) -> Rpc {
    let day = |key: &str| clock::day(args[key].as_str().unwrap_or_default().trim()).ok_or_else(|| tell(format!("Send `{key}` as YYYY-MM-DD, such as 2027-01-15.")));
    let (from, to) = (day("from")?, day("to")?);
    let long = (to - from).num_days();
    if !(0..=MOST_DAYS).contains(&long) {
        return Err(tell("`to` must be on or after `from`, at most 366 days apart."));
    }
    let all = store::all(app)?;
    let (a, b) = (clock::show_day(from), clock::show_day(to));
    // A day more, for the days of this computer and those of GMT are not the same.
    let dues = due::build(&all, (to - clock::today()).num_days() + 1);
    let mine = dues.iter().filter(|d| (a.as_str()..=b.as_str()).contains(&d.date.as_str())).filter(|d| match d.contract {
        Some(id) => all.get(id).is_some_and(|r| !r.sample),
        None => !all.tasks.iter().any(|t| d.row == t.id && t.sample),
    });
    let mut out: Vec<Value> = mine
        .take(MOST_DATES + 1)
        .map(|d| {
            let r = d.contract.and_then(|id| all.get(id));
            let ship = r.map(|r| if r.kind == "tc" { text(&r.doc, "vessel") } else { text(&r.doc, "cargo") }).unwrap_or_default();
            let what = due::said(|k, v| app.t(k, v), d);
            let name = if ship.is_empty() { what } else { format!("{ship} · {what}") };
            let kind = if d.what == "last_redelivery" { "redelivery" } else { d.kind };
            json!({ "id": d.key, "kind": kind, "name": name, "date": d.date, "time": d.time, "base": d.base })
        })
        .collect();
    let more = out.len() > MOST_DATES;
    out.truncate(MOST_DATES);
    done(format!("{} dates from {a} to {b}.", out.len()), json!({ "rows": out, "more": more }))
}

/// A number as text, or null when it is open.
fn number(v: &Value) -> Value {
    json!(frac(v).map(|n| n.text(4)))
}

fn word(v: &Value) -> Value {
    json!(v.as_str().filter(|w| !w.is_empty()))
}

fn percent(r: &Rec) -> Value {
    let all = rows(&r.doc, "comms").iter().filter(|x| period::comm_unit(&r.kind, x) == "pct").filter_map(|x| frac(&x["rate"]));
    json!(all.reduce(|a, b| a + b).map(|n| n.text(4)))
}

fn terms_of(all: &All, r: &Rec) -> Value {
    let d = &r.doc;
    let tc = r.kind == "tc";
    let (from, to) = cargo::laycan(d);
    let (min, max, _) = if tc { (None, None, false) } else { cargo::limits(d) };
    let ports: Vec<Value> = if tc {
        [("delivery", "delivery"), ("redelivery", "redelivery")].iter().filter(|(k, _)| !text(&d[*k], "port").is_empty()).map(|(k, way)| json!({ "way": way, "port": d[*k]["port"], "qty": null, "rate": null, "terms": null })).collect()
    } else {
        rows(d, "ports").iter().map(|p| json!({ "way": p["way"], "port": word(&p["port"]), "qty": number(&p["qty"]), "rate": number(&p["rate"]), "terms": word(&p["terms"]) })).collect()
    };
    let (rate, unit) = list::rate(all, r);
    let rate = if unit.is_null() { Value::Null } else { json!({ "unit": unit, "rate": number(&rate) }) };
    let dem = |key: &str| number(&d["dem"][key]);
    json!({
        "id": r.id, "no": r.no, "kind": r.kind, "side": r.side, "vessel": word(&d["vessel"]), "party": word(&d["party"]), "cargo": word(&d["cargo"]), "qty": number(&d["qty"]), "min": min.map(|n| n.text(3)),
        "max": max.map(|n| n.text(3)), "unit": word(&d["unit"]), "currency": d["currency"], "laycan": { "from": clock::wide(from), "to": clock::wide(to) }, "ports": ports,
        "load_hours": dem("load_hours"), "dis_hours": dem("dis_hours"), "reversible": if tc { Value::Null } else { json!(d["dem"]["reversible"] == true) },
        "load_dem": dem("load_dem"), "load_des": dem("load_des"), "dis_dem": dem("dis_dem"), "dis_des": dem("dis_des"), "per": word(&d["dem"]["per"]),
        "freight": if tc { Value::Null } else { rate.clone() }, "hire": if tc { rate } else { Value::Null }, "commission": percent(r),
    })
}

/// Agreed, and not called off.
fn agreed(r: &Rec) -> bool {
    match r.kind.as_str() {
        "tc" => matches!(r.status.as_str(), "fixed" | "delivered" | "redelivered"),
        "voyage" => cargo::settled(&r.status),
        _ => matches!(r.status.as_str(), "confirmed" | "closed"),
    }
}

pub fn terms(app: &App, args: &Value) -> Rpc {
    let all = store::all(app)?;
    let limit = usize::try_from(args["limit"].as_i64().unwrap_or(20)).unwrap_or(1).clamp(1, 50);
    let q = s(args, "q").trim().to_lowercase();
    let id = args["id"].as_i64();
    let hit = |r: &&Rec| {
        let words = format!("{} {} {} {}", r.no, text(&r.doc, "vessel"), view::title(&r.kind, &r.doc), text(&r.doc, "party")).to_lowercase();
        agreed(r) && !r.sample && id.is_none_or(|id| r.id == id) && q.split_whitespace().all(|w| words.contains(w))
    };
    let out: Vec<Value> = all.charters().filter(hit).take(limit).map(|r| terms_of(&all, r)).collect();
    done(format!("{} charters that are fixed or confirmed.", out.len()), json!({ "rows": out }))
}

