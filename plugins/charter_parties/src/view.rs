//! One charter as the screen shows it: the terms, what follows from them, what is missing, and what belongs to it.
use crate::cargo;
use crate::doc::{self, fields, rows, text};
use crate::hire::Hire;
use crate::num::comma;
use crate::period;
use crate::store::{self, Cut, Mark, Rec};
use crate::{files, tasks};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};

/// Rows of the record of changes that come with a charter.
const LOG: usize = 50;
pub const TC: &[&str] = &["subjects", "fixed", "delivered", "redelivered"];
pub const VOYAGE: &[&str] = &["opportunity", "target", "enquiry", "offer", "confirmed", "fixed", "scheduled"];
pub const COA: &[&str] = &["pending", "confirmed", "closed"];
/// What both sides agreed on.
pub const AGREED: &[&str] =
    &["party", "side", "cargo", "qty", "unit", "tol_pct", "tol", "min", "max", "laycan", "ports", "options", "freight", "comms", "dem", "surcharges", "currency"];

pub fn steps(kind: &str) -> &'static [&'static str] {
    match kind {
        "tc" => TC,
        "voyage" => VOYAGE,
        _ => COA,
    }
}

/// The status a new charter begins with, and one goes back to when it is opened again.
pub fn first_status(kind: &str) -> &'static str {
    match kind {
        "tc" => "subjects",
        "voyage" => "enquiry",
        _ => "pending",
    }
}

/// The ship of a time charter, or the cargo and how much of it.
pub fn title(kind: &str, doc: &Value) -> String {
    if kind == "tc" {
        return text(doc, "vessel").to_string();
    }
    [text(doc, "cargo").to_string(), doc["qty"].as_str().map(comma).unwrap_or_default()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ")
}

/// Names of fields without which something cannot be calculated or told, and of those that are good to have.
pub fn checks(kind: &str, doc: &Value, lifts: Option<usize>) -> Value {
    let mut must: Vec<String> = vec![];
    let mut some: Vec<String> = vec![];
    let empty = |name: &str| doc[name].is_null() || doc[name] == "" || doc[name].as_array().is_some_and(Vec::is_empty);
    let laycan = doc["laycan"]["from"].is_null() || doc["laycan"]["to"].is_null();
    let need = |list: &mut Vec<String>, all: &[(&str, bool)]| list.extend(all.iter().filter(|x| x.1).map(|x| x.0.to_string()));
    if kind == "tc" {
        let s = period::span(doc);
        need(&mut must, &[("delivery/est", s.start.is_none()), ("redelivery/est", s.end.is_none()), ("hire", empty("hire"))]);
        must.extend(rows(doc, "hire").iter().filter(|r| r["rate"].is_null()).map(|r| format!("hire/{}/rate", text(r, "id"))));
        let port = |p: &str| text(&doc[p], "port").is_empty();
        need(&mut some, &[
            ("party", empty("party")), ("cp_date", empty("cp_date")), ("delivery/port", port("delivery")), ("redelivery/port", port("redelivery")), ("notices", empty("notices")),
            ("laycan", laycan && doc["delivery"]["act"].is_null()),
        ]);
        for r in rows(doc, "fuels") {
            for (price, act, est) in [("del_price", "del_act", "del_est"), ("red_price", "red_act", "red_est")] {
                if r[price].is_null() && !(r[act].is_null() && r[est].is_null()) {
                    some.push(format!("fuels/{}/{price}", text(r, "id")));
                }
            }
        }
    } else if kind == "voyage" {
        let (load, dis) = (cargo::port(doc, "load").is_empty(), cargo::port(doc, "dis").is_empty());
        need(&mut must, &[("laycan", laycan), ("qty", empty("qty")), ("ports", load)]);
        let fit = doc["use_coa"] != true && cargo::fits(doc, rows(doc, "freight")).is_none_or(|r| r["rate"].is_null());
        need(&mut some, &[("party", empty("party")), ("ports", dis && !load), ("freight", fit), ("dem/load_dem", doc["dem"]["load_dem"].is_null() && doc["dem"]["dis_dem"].is_null()), ("cp_date", empty("cp_date"))]);
        some.extend(rows(doc, "ports").iter().flat_map(|r| ["rate", "terms"].iter().filter(|k| r[**k].is_null() || r[**k] == "").map(|k| format!("ports/{}/{k}", text(r, "id")))));
    } else {
        need(&mut must, &[("start", empty("start")), ("end", empty("end")), ("qty", empty("qty"))]);
        let tol = matches!(text(doc, "tol"), "MOLOO" | "MOLCO" | "MOO" | "MCO" | "LOO" | "LCO") && empty("tol_pct");
        need(&mut some, &[("party", empty("party")), ("tol", tol), ("liftings", lifts == Some(0)), ("noms", empty("noms")), ("freight", empty("freight"))]);
    }
    json!({ "level": if !must.is_empty() { "must" } else if !some.is_empty() { "some" } else { "ok" }, "must": must, "some": some })
}

/// What belongs to a charter besides its terms.
#[derive(Default)]
pub struct Around {
    pub marks: Vec<Mark>,
    pub cuts: Vec<Cut>,
    pub coa: Option<Rec>,
    pub lifts: Vec<Rec>,
}

pub fn around(c: &Connection, r: &Rec) -> Out<Around> {
    Ok(Around {
        marks: if r.kind == "tc" { store::marks(c, r.id)? } else { vec![] },
        cuts: if r.kind == "tc" { store::cuts(c, r.id)? } else { vec![] },
        coa: r.coa.map_or(Ok(None), |id| store::get(c, id))?,
        lifts: if r.kind == "coa" { store::liftings(c, r.id)? } else { vec![] },
    })
}

pub struct Shown {
    pub calc: Value,
    pub gone: Vec<Value>,
    pub too_many: bool,
}

/// Everything that follows from the terms.
pub fn calc(settings: &Value, kind: &str, doc: &Value, a: &Around) -> Shown {
    let mut out = follows(settings, kind, doc, a);
    out.calc["narrow_out"] = json!(crate::check::outside(doc));
    out
}

fn follows(settings: &Value, kind: &str, doc: &Value, a: &Around) -> Shown {
    let lifts: Vec<&Rec> = a.lifts.iter().collect();
    match kind {
        "tc" => {
            let span = period::span(doc);
            let hire = Hire::new(doc, &span, store::rules(settings));
            let mut calc = period::json(doc, &span);
            calc["hires"] = hire.json(&a.marks, &a.cuts);
            Shown { calc, gone: hire.gone(&a.marks, &a.cuts), too_many: hire.too_many }
        }
        "voyage" => Shown { calc: cargo::voyage(doc, a.coa.as_ref().map(|r| &r.doc)), gone: vec![], too_many: false },
        _ => Shown { calc: cargo::coa(doc, &lifts), gone: vec![], too_many: false },
    }
}

/// A charter that is there.
pub fn of(c: &Connection, id: i64) -> Out<Value> {
    let r = store::need(c, id)?;
    build(c, &r)
}

pub fn build(c: &Connection, r: &Rec) -> Out<Value> {
    let a = around(c, r)?;
    let shown = calc(&store::settings(c)?, &r.kind, &r.doc, &a);
    let (log, more) = store::log(c, r.id, None, LOG)?;
    let lifts: Vec<&Rec> = a.lifts.iter().collect();
    let locked: Vec<&str> = if r.dead() { fields(&r.kind).map(|f| f.0).chain(["side"]).collect() } else if r.locked() { AGREED.to_vec() } else { vec![] };
    Ok(json!({
        "id": r.id, "v": r.v, "no": r.no, "kind": r.kind, "side": r.side, "status": r.status, "sample": r.sample, "template": r.template,
        "coa": a.coa.as_ref().map(|x| json!({ "id": x.id, "no": x.no, "name": title("coa", &x.doc) })), "seq": r.seq, "firm": r.firm,
        "title": title(&r.kind, &r.doc), "sub": r.doc["party"], "doc": r.doc, "calc": shown.calc, "locked": locked,
        "lock": if r.dead() { Some("cancelled") } else { r.locked().then_some("confirmed") },
        "checks": checks(&r.kind, &r.doc, Some(a.lifts.len())), "steps": if r.dead() { &[] } else { steps(&r.kind) },
        "tasks": tasks::of(c, r.id)?.iter().map(|t| t.json(Some(r))).collect::<Vec<_>>(), "files": files::of(c, r.id)?, "log": log, "log_more": more,
        "liftings": (r.kind == "coa").then(|| cargo::liftings(&r.doc, &lifts)), "gone": shown.gone,
    }))
}

/// One that is not saved yet.
pub fn draft(settings: &Value, kind: &str, side: &str, doc: &Value, coa: Option<Rec>) -> Value {
    let about = coa.as_ref().map(|x| json!({ "id": x.id, "no": x.no, "name": title("coa", &x.doc) }));
    let a = Around { coa, ..Around::default() };
    let shown = calc(settings, kind, doc, &a);
    json!({
        "id": null, "v": 0, "no": "", "kind": kind, "side": side, "status": first_status(kind), "sample": false, "template": null, "coa": about, "seq": null, "firm": true,
        "title": title(kind, doc), "sub": doc["party"], "doc": doc, "calc": shown.calc, "locked": [], "lock": null, "checks": checks(kind, doc, None), "steps": if kind == "tc" { &TC[..2] } else { steps(kind) },
        "tasks": [], "files": [], "log": [], "log_more": false, "liftings": (kind == "coa").then(|| cargo::liftings(doc, &[])), "gone": [],
    })
}

/// The empty terms of a new charter, with the first values of the settings.
pub fn blank(settings: &Value, kind: &str) -> Value {
    doc::whole(kind, &json!({ "currency": settings["currency"], "cycle": settings["cycle"] }), &mut vec![])
}
