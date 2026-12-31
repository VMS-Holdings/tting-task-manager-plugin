//! What is missing or odd in a sheet. Nothing here stops the person.
use crate::calc::{Calc, laden};
use crate::ctx::Ctx;
use crate::places::Places;
use crate::route::{self, SHORT};
use crate::sea::CANALS;
use crate::store::{Doc, What, rules};
use crate::toll::canal_of;
use crate::val::{money, n, rows, text};
use crate::{fuel, vessels};
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};

struct List(Vec<Value>);

impl List {
    fn add(&mut self, key: &str, vars: Value, path: String) {
        self.0.push(json!({ "key": format!("check.{key}"), "vars": vars, "path": path, "tab": null }));
    }

    fn record(&mut self, key: &str, port: &str, path: String) {
        self.0.push(json!({ "key": format!("check.{key}"), "vars": { "port": port }, "path": path, "tab": "legs" }));
    }
}

fn named(v: &Value, i: usize) -> String {
    let t = text(v);
    if t.is_empty() { format!("#{}", i + 1) } else { t.into() }
}

pub fn of(x: &Ctx, d: &Doc, k: &Calc, vessel_changed: bool) -> Out<Vec<Value>> {
    let b = &d.body;
    let places = Places::load(x.c)?;
    let mut out = List(vec![]);
    if vessel_changed {
        out.add("other_vessel", json!({}), "vessel/name".into());
    }
    if d.kind != "tc" {
        cargo(b, k, &mut out);
        legs(b, k, &places, &mut out);
    }
    if d.kind != "relet" {
        for f in k.fuels.iter().filter(|f| f.used > 1e-9 && f.price.is_none()) {
            out.add("no_price", json!({ "fuel": f.fuel }), format!("prices/{}", f.fuel));
        }
        for s in rows(&k.stock["short"]) {
            let i = rows(&b["legs"]).iter().position(|l| l["id"] == s["leg"]).unwrap_or(0);
            out.add("fuel_short", json!({ "port": named(&b["legs"][i]["port"], i), "fuel": s["fuel"], "qty": money(n(&s["qty"]), 1) }), "stock".into());
        }
    }
    if d.what != What::Option {
        records(b, x.now, &mut out);
    }
    Ok(out.0)
}

fn cargo(b: &Value, k: &Calc, out: &mut List) {
    for (i, c) in rows(&b["cargo"]).iter().enumerate() {
        let (id, name) = (text(&c["id"]), named(&c["name"], i));
        if k.cargo[i].own.freight == 0.0 {
            out.add("no_freight", json!({ "cargo": name }), format!("cargo/{id}/{}", if n(&c["qty"]) > 0.0 { "rate" } else { "qty" }));
        }
        let (on, off) = (!c["leg_load"].is_null(), !c["leg_discharge"].is_null());
        if !on || (!off && rows(&c["splits"]).is_empty()) {
            out.add("cargo_off_route", json!({ "cargo": name }), format!("cargo/{id}/{}", if on { "discharge" } else { "load" }));
        } else if !off {
            out.add("qty_differs", json!({ "cargo": name }), format!("cargo/{id}/qty"));
        }
    }
    if let (Some(tons), Some(qty)) = (k.loadable["tons"].as_f64(), k.qty) && qty > tons + 1e-6 {
        out.add("over_loadable", json!({ "tons": money(tons, 0) }), format!("cargo/{}/qty", text(&b["cargo"][0]["id"])));
    }
}

fn legs(b: &Value, k: &Calc, places: &Places, out: &mut List) {
    let all = rows(&b["legs"]);
    let (loaded, rules) = (laden(all), rules(b));
    for (i, (l, o)) in all.iter().zip(&k.legs).enumerate() {
        let p = |cell: &str| format!("legs/{}/{cell}", o.id);
        let port = named(&l["port"], i);
        let kind = text(&l["type"]);
        let say = json!({ "port": port });
        if !text(&l["port"]).is_empty() && text(&l["tz"]).is_empty() {
            out.add("no_tz", say.clone(), p("port"));
        }
        if i == 0 {
            continue;
        }
        if l["miles"].is_null() && l["record"]["miles"].is_null() {
            out.add("no_miles", say.clone(), p("miles"));
        }
        let table = l["speed"].as_f64().is_some_and(|v| fuel::between(b, v, loaded[i]).is_none());
        if table || (o.speed.is_none() && o.miles > 0.0) {
            out.add("speed_unknown", say.clone(), p("speed"));
        }
        if l["by"] == "guess" && n(&l["miles"]) < SHORT {
            out.add("short_guess", say.clone(), p("miles"));
        }
        if (kind == "load" || kind == "discharge") && o.qty > 0.0 && n(&l["rate"]) <= 0.0 && l["work"].is_null() {
            out.add("no_rate", say.clone(), p("rate"));
        }
        if kind != "pass" && l["zone_port"] != true && places.find(text(&l["port"])).is_some_and(|p| p.zone_in(rules.zones)) {
            out.add("zone_port", say, p("zone_port"));
        }
        if let Some(c) = canal_of(l).filter(|_| o.charge == 0.0 && l["record"]["charge"]["state"].is_null()) {
            out.add("no_toll", json!({ "canal": c }), p("charge"));
        }
        let near = |c: &str| [&all[i - 1], l].iter().any(|l| canal_of(l) == Some(c));
        let way = if b["canals"] == json!({ "suez": false, "panama": false, "kiel": false }) { None } else { route::way(b, i, &l["via"], text(&b["route"]), places, &rules) };
        for c in CANALS.into_iter().filter(|c| way.as_ref().is_some_and(|w| w.canals.contains(c)) && !near(c)) {
            out.add("no_canal_row", json!({ "canal": c }), format!("legs/{}", o.id));
        }
    }
}

fn records(b: &Value, now: i64, out: &mut List) {
    let all = rows(&b["legs"]);
    let wrote = |l: &Value| ["arrived", "sailed"].iter().any(|k| !l["record"][*k].is_null());
    let last = all.iter().rposition(wrote).unwrap_or(0);
    for (i, l) in all.iter().enumerate() {
        let (port, id) = (named(&l["port"], i), text(&l["id"]));
        if i < last && !wrote(l) {
            out.record("empty_record", &port, format!("legs/{id}/record/{}", if i == 0 { "sailed" } else { "arrived" }));
        }
        if i > 0 && l["record"]["arrived"].is_null() && !l["record"]["sailed"].is_null() {
            out.record("no_arrival", &port, format!("legs/{id}/record/arrived"));
        }
        for k in ["arrived", "sailed"] {
            if l["record"][k].as_i64().is_some_and(|t| t > now) {
                out.record("future", &port, format!("legs/{id}/record/{k}"));
            }
        }
    }
}

/// Whether the copy of a ship in a sheet is no longer as in the list.
pub fn vessel_changed(x: &Ctx, d: &Doc) -> Out<bool> {
    if d.what == What::Milestone { Ok(false) } else { vessels::differs(x, &d.body["vessel"]) }
}
