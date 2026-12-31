//! Changing a sheet: single cells with what follows from them, and rows.
use crate::calc::{Real, calc, laden};
use crate::legs;
use crate::places::Places;
use crate::shape::{self, BODY, Reading, Shape};
use crate::val::{at, find, find_mut, holder, list_mut, n, rows, spot, text};
use crate::{diff, fuel, offhire, tc};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

/// A sheet while it is changed.
pub struct Sheet<'a> {
    pub kind: &'a str,
    /// Records can be written.
    pub voyage: bool,
    pub places: &'a Places,
    pub zones: u8,
    pub notes: Vec<Value>,
}

/// The time zone a time at this path is written in: that of its row, else of the first port.
fn zone_of<'b>(b: &'b Value, path: &str) -> &'b str {
    let mut p = path.split('/');
    let own = (p.next() == Some("legs")).then(|| p.next().and_then(|id| find(&b["legs"], id))).flatten();
    text(&own.unwrap_or(&b["legs"][0])["tz"])
}

pub fn clean(b: &Value, path: &str, v: &Value, notes: &mut Vec<Value>) -> Out<Value> {
    let (shape, named) = shape::at(BODY, path).ok_or_else(|| user("bad.path"))?;
    if matches!(shape, Shape::Kept) {
        return Err(user("bad.path"));
    }
    if named && v.is_null() {
        return Ok(Value::Null);
    }
    let mut r = Reading { tz: zone_of(b, path), notes: vec![] };
    let v = shape::clean(shape, v, &mut r)?;
    notes.extend(r.notes);
    Ok(v)
}

impl Sheet<'_> {
    /// Writes one cell and what follows from it.
    pub fn set(&mut self, b: &mut Value, path: &str, v: &Value) -> Out<()> {
        let parts: Vec<&str> = path.split('/').collect();
        let locked = !b["lock"].is_null();
        if locked && matches!(parts[..], ["cargo", _, "rate" | "total"]) {
            return Err(user("bad.locked"));
        }
        if let ["legs", id, "record", ..] = parts[..] {
            if !self.voyage {
                return Err(user("bad.path"));
            }
            if parts.len() > 3 && let Some(l) = find_mut(&mut b["legs"], id).filter(|l| l["record"].is_null()) {
                l["record"] = shape::blank_record();
            }
        }
        let v = clean(b, path, v, &mut self.notes)?;
        let old = rows(&b["legs"]).to_vec();
        // A row that is gone must not come back as half a row.
        let dir = path.rsplit_once('/').map(|(d, _)| d);
        if let Some(d) = dir.filter(|d| at(b, d).is_null() && !v.is_null()) && let Some((shape, true)) = shape::at(BODY, d) {
            // The first cell of a fuel or a currency that has no entry yet.
            diff::put(BODY, b, d, &shape::blank(shape));
        }
        if at(b, path).is_null() && v.is_null() {
            return Ok(());
        }
        if dir.is_some_and(|d| at(b, d).is_null()) || !diff::put(BODY, b, path, &v) {
            return Err(user("error.gone"));
        }
        match parts[..] {
            ["cargo", id, "out", key @ ("rate" | "total" | "qty")] | ["cargo", id, key @ ("rate" | "total" | "qty")] => {
                let c = find_mut(&mut b["cargo"], id).ok_or_else(|| user("error.gone"))?;
                let qty = n(&c["qty"]);
                if key == "qty" {
                    if rows(&c["splits"]).iter().map(|s| n(&s["qty"])).sum::<f64>() > qty + 1e-9 {
                        return Err(user("bad.range"));
                    }
                    follow_total(c, qty);
                    if c["out"].is_object() {
                        follow_total(&mut c["out"], qty);
                    }
                } else {
                    let terms = if parts[2] == "out" { &mut c["out"] } else { c };
                    if key == "rate" { terms["total"] = Value::Null } else { follow_total(terms, qty) }
                }
            }
            ["cargo", id, end @ ("load" | "discharge")] => self.follow(b, id, end)?,
            ["cargo", id, key @ ("leg_load" | "leg_discharge")] => {
                let kind = &key[4..];
                if !v.is_null() {
                    let port = find(&b["legs"], text(&v)).filter(|l| l["type"] == kind).map(|l| l["port"].clone()).ok_or_else(|| user("error.gone"))?;
                    find_mut(&mut b["cargo"], id).ok_or_else(|| user("error.gone"))?[kind] = port;
                }
            }
            ["legs", id, "port"] => {
                let l = find_mut(&mut b["legs"], id).ok_or_else(|| user("error.gone"))?;
                legs::know_port(l, self.places, self.zones);
                legs::tell_cargo(b, id);
                legs::settle(&old, b);
            }
            ["legs", id, "type"] => {
                if spot(&b["legs"], id) == Some(0) || v == "start" {
                    return Err(user("bad.first_leg"));
                }
                for (key, kind) in [("leg_load", "load"), ("leg_discharge", "discharge")] {
                    list_mut(b, "cargo").iter_mut().filter(|c| c[key] == id && v != kind).for_each(|c| c[key] = Value::Null);
                }
                if v != "discharge" {
                    list_mut(b, "cargo").iter_mut().for_each(|c| list_mut(c, "splits").retain(|s| s["leg"] != id));
                }
                legs::tidy_groups(b);
            }
            ["legs", id, "speed"] if v.is_number() && !self.knows_speed(b, id) => return Err(user("bad.speed_between")),
            ["legs", id, key @ ("miles" | "zone_miles" | "via" | "speed" | "set" | "rate" | "idle" | "work")] => leg_cell(b, id, key, &v, &old),
            _ => {}
        }
        Ok(())
    }

    fn knows_speed(&self, b: &Value, id: &str) -> bool {
        let legs = rows(&b["legs"]);
        spot(&b["legs"], id).is_some_and(|i| fuel::between(b, n(&legs[i]["speed"]), laden(legs)[i]).is_some())
    }

    fn follow(&mut self, b: &mut Value, cargo: &str, end: &str) -> Out<()> {
        let went = legs::follow_cargo(b, cargo, end, self.places, self.zones)?;
        self.rows_gone(went);
        Ok(())
    }

    fn rows_gone(&mut self, went: usize) {
        if went > 0 {
            self.notes.push(json!({ "key": "note.rows_gone", "vars": { "n": went }, "undo": true }));
        }
    }

    /// Adds a row behind `after`, or at the end, and gives its id.
    pub fn add(&mut self, b: &mut Value, list: &str, leg: &str, after: &Value, given: &Value) -> Out<String> {
        let path = shape::list_path(list, leg).ok_or_else(|| user("bad.path"))?;
        if list == "steps" && b["tc"].is_null() {
            return Err(user("bad.path"));
        }
        let Some((Shape::List(_, most), _)) = shape::at(BODY, &path) else { return Err(user("bad.path")) };
        let (prefix, mut row) = shape::blank_row(list).ok_or_else(|| user("bad.path"))?;
        if rows(at(b, &path)).len() >= *most {
            return Err(user("error.too_many"));
        }
        let id = shape::new_id(prefix);
        row["id"] = json!(id);
        if list == "sets" {
            let like = rows(at(b, &path)).first().cloned().unwrap_or_default();
            for t in ["main", "main_zone", "aux", "aux_zone"] {
                row[t]["fuel"] = json!(text(&like[t]["fuel"]));
            }
        }
        if list == "cargo" && self.kind == "relet" {
            row["out"] = shape::blank_terms();
        }
        let old = rows(&b["legs"]).to_vec();
        let (o, last) = holder(b, &path).filter(|(o, _)| !o.is_null()).ok_or_else(|| user("error.gone"))?;
        let all = list_mut(o, last);
        let first = (list == "legs") as usize;
        let place = after.as_str().and_then(|a| all.iter().position(|r| r["id"] == a)).map_or(all.len(), |i| i + 1).max(first.min(all.len()));
        all.insert(place, row);
        if list == "legs" {
            if given["type"] == "start" {
                return Err(user("bad.first_leg"));
            }
            legs::settle(&old, b);
        }
        // The ports last: what they bring about looks at the other cells.
        let given = given.as_object().cloned().unwrap_or_default();
        let late = |k: &str| matches!(k, "load" | "discharge" | "port") as u8 + (k == "discharge") as u8;
        let mut cells: Vec<(&String, &Value)> = given.iter().filter(|(k, _)| *k != "id").collect();
        cells.sort_by_key(|(k, _)| late(k));
        for (k, v) in cells {
            self.set(b, &format!("{path}/{id}/{k}"), v)?;
        }
        Ok(id)
    }

    pub fn remove(&mut self, b: &mut Value, list: &str, leg: &str, ids: &[String]) -> Out<()> {
        let path = shape::list_path(list, leg).ok_or_else(|| user("bad.path"))?;
        let gone = |r: &Value| ids.iter().any(|i| r["id"] == i.as_str());
        let there = rows(at(b, &path));
        if !there.iter().any(gone) {
            return Err(user("error.gone"));
        }
        if list == "legs" && gone(&there[0]) {
            return Err(user("bad.first_leg"));
        }
        if list == "sets" && there.iter().all(gone) {
            return Err(user("bad.range"));
        }
        let old = rows(&b["legs"]).to_vec();
        let used: Vec<String> = if list == "cargo" {
            let of = |c: &Value| [c["leg_load"].clone(), c["leg_discharge"].clone()].into_iter().chain(rows(&c["splits"]).iter().map(|s| s["leg"].clone())).collect::<Vec<_>>();
            there.iter().filter(|c| gone(c)).flat_map(of).filter_map(|v| v.as_str().map(String::from)).collect()
        } else {
            vec![]
        };
        if let Some((o, last)) = holder(b, &path) {
            list_mut(o, last).retain(|r| !gone(r));
        }
        match list {
            "cargo" => {
                let went = legs::drop_unused(b, &used);
                self.rows_gone(went);
            }
            "legs" => {
                legs::forget_legs(b);
                legs::settle(&old, b);
                through(b, &old);
            }
            "sets" => {
                let sets = b["vessel"]["sets"].clone();
                if find(&sets, text(&b["set"])).is_none() {
                    b["set"] = sets[0]["id"].clone();
                }
                forget_sets(b);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn move_row(&mut self, b: &mut Value, list: &str, leg: &str, id: &str, to: usize) -> Out<()> {
        let path = shape::list_path(list, leg).ok_or_else(|| user("bad.path"))?;
        let from = spot(at(b, &path), id).ok_or_else(|| user("error.gone"))?;
        if list == "legs" && (from == 0 || to == 0) {
            return Err(user("bad.first_leg"));
        }
        let old = rows(&b["legs"]).to_vec();
        if let Some((o, last)) = holder(b, &path) {
            let all = list_mut(o, last);
            let row = all.remove(from);
            all.insert(to.min(all.len()), row);
        }
        if list == "legs" {
            legs::settle(&old, b);
        }
        Ok(())
    }

    /// Discharges a part of a cargo at another port.
    pub fn split(&mut self, b: &mut Value, cargo: &str, port: &str, qty: f64) -> Out<()> {
        let c = find(&b["cargo"], cargo).ok_or_else(|| user("error.gone"))?;
        let split: f64 = rows(&c["splits"]).iter().map(|s| n(&s["qty"])).sum();
        if port.trim().is_empty() {
            return Err(user("bad.name"));
        }
        if qty <= 0.0 || qty > n(&c["qty"]) - split - 1e-9 {
            return Err(user("bad.range"));
        }
        let from = find(&b["legs"], text(&c["leg_discharge"])).cloned().ok_or_else(|| user("error.gone"))?;
        let id = self.add(b, "legs", "", &from["id"], &json!({ "type": "discharge", "port": port, "rate": from["rate"], "idle": from["idle"] }))?;
        let (prefix, mut row) = shape::blank_row("splits").ok_or_else(|| user("bad.path"))?;
        row["id"] = json!(shape::new_id(prefix));
        row["leg"] = json!(id);
        row["qty"] = json!(qty);
        if let Some(c) = find_mut(&mut b["cargo"], cargo) {
            list_mut(c, "splits").push(row);
        }
        Ok(())
    }
}

/// A fixed total sets the rate.
fn follow_total(terms: &mut Value, qty: f64) {
    if let Some(total) = terms["total"].as_f64() {
        terms["rate"] = json!((qty > 0.0).then_some(total / qty));
    }
}

/// When only a passage or a canal went, the way through it is the sum of its two parts.
fn through(b: &mut Value, old: &[Value]) {
    for l in list_mut(b, "legs").iter_mut().filter(|l| l["miles"].is_null()) {
        let Some(i) = old.iter().position(|o| o["id"] == l["id"]) else { continue };
        let mut parts = vec![&old[i]];
        for o in old[1.min(i)..i].iter().rev().take_while(|o| o["type"] == "canal" || o["type"] == "pass") {
            parts.push(o);
        }
        if parts.len() > 1 && parts.iter().all(|p| p["miles"].is_number()) {
            l["miles"] = json!(parts.iter().map(|p| n(&p["miles"])).sum::<f64>());
            l["zone_miles"] = json!(parts.iter().map(|p| n(&p["zone_miles"])).sum::<f64>());
            l["by"] = json!(if parts.iter().all(|p| p["by"] == "hand") { "hand" } else { "guess" });
        }
    }
}

pub fn forget_sets(b: &mut Value) {
    let sets = b["vessel"]["sets"].clone();
    list_mut(b, "legs").iter_mut().filter(|l| find(&sets, text(&l["set"])).is_none()).for_each(|l| l["set"] = Value::Null);
}

fn leg_cell(b: &mut Value, id: &str, key: &str, v: &Value, old: &[Value]) {
    let was = old.iter().find(|l| l["id"] == id).cloned().unwrap_or_default();
    let group = was["group"].clone();
    let first = rows(&b["legs"]).iter().find(|l| !group.is_null() && l["group"] == group).map(|l| text(&l["id"]).to_string());
    let Some(l) = find_mut(&mut b["legs"], id) else { return };
    match key {
        "miles" => {
            // The zone of an estimate shrinks with it. One written by hand is the person's own.
            if was["by"] != "hand" && n(&was["miles"]) > 0.0 && v.is_number() {
                l["zone_miles"] = json!(n(&was["zone_miles"]) * n(v) / n(&was["miles"]));
            }
            if v.is_null() {
                l["zone_miles"] = Value::Null;
            } else if l["zone_miles"].is_null() {
                l["zone_miles"] = json!(0);
            }
            l["by"] = if v.is_null() { Value::Null } else { json!("hand") };
            l["via"] = json!([]);
        }
        "zone_miles" => l["by"] = if l["miles"].is_null() { Value::Null } else { json!("hand") },
        "via" => l["by"] = json!(if rows(v).is_empty() { "guess" } else { "route" }),
        "set" => l["speed"] = Value::Null,
        "rate" if first.is_some() => list_mut(b, "legs").iter_mut().filter(|l| l["group"] == group).for_each(|l| l["rate"] = v.clone()),
        // The waiting of a group stands in its first row.
        "idle" if first.as_deref().is_some_and(|f| f != id) => {
            l["idle"] = json!(0);
            if let Some(f) = find_mut(&mut b["legs"], &first.unwrap_or_default()) {
                f["idle"] = v.clone();
            }
        }
        _ => {}
    }
}

/// What must not be in a sheet, each with its place. An edit that brings a new one is not saved.
pub fn faults(b: &Value, kind: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = vec![];
    for c in rows(&b["cargo"]) {
        for (t, p) in [(c, ""), (&c["out"], "/out")] {
            if n(&t["address"]) + n(&t["broker"]) + n(&t["tax"]) >= 100.0 {
                out.push(("bad.percent", format!("cargo/{}{p}", text(&c["id"]))));
            }
        }
    }
    let t = &b["tc"];
    if n(&t["address"]) + n(&t["broker"]) >= 100.0 {
        out.push(("bad.percent", "tc".into()));
    }
    if kind == "tc" {
        let begin = tc::begin(b, b["start"].as_i64());
        if begin.is_none() && rows(&t["steps"]).iter().any(|s| !s["until"].is_null()) {
            out.push(("bad.start_first", "tc/steps".into()));
        }
        if tc::periods(t, begin).is_none() {
            out.push(("bad.steps", "tc/steps".into()));
        }
    }
    if b["comms"]["by"] == "calendar" && b["start"].is_null() {
        out.push(("bad.start_first", "comms".into()));
    }
    if find(&b["vessel"]["sets"], text(&b["set"])).is_none() {
        out.push(("error.gone", "set".into()));
    }
    for (cur, r) in b["rates"].as_object().into_iter().flatten() {
        if n(&r["rate"]) <= 0.0 {
            out.push(("bad.rate", format!("rates/{cur}")));
        }
    }
    currencies(b, "", &b["rates"], &mut out);
    leg_faults(b, &mut out);
    out
}

/// Every amount in a currency has to have its rate.
fn currencies(v: &Value, path: &str, rates: &Value, out: &mut Vec<(&'static str, String)>) {
    match v {
        Value::Object(o) => {
            if let Some(cur) = o.get("cur").and_then(Value::as_str) && rates[cur].is_null() {
                out.push(("bad.no_currency", path.into()));
            }
            o.iter().for_each(|(k, v)| currencies(v, &format!("{path}/{k}"), rates, out));
        }
        Value::Array(a) => a.iter().for_each(|v| currencies(v, &format!("{path}/{}", text(&v["id"])), rates, out)),
        _ => {}
    }
}

fn leg_faults(b: &Value, out: &mut Vec<(&'static str, String)>) {
    let legs = rows(&b["legs"]);
    let mut last: Option<i64> = b["start"].as_i64().filter(|_| legs[0]["record"]["sailed"].is_null());
    let nothing = Value::Null;
    for (i, l) in legs.iter().enumerate() {
        let p = |k: &str| format!("legs/{}/{k}", text(&l["id"]));
        let rec = &l["record"];
        for (o, k) in [(l, "zone_miles"), (rec, "record/zone_miles")] {
            let miles = o["miles"].as_f64().or(l["miles"].as_f64());
            if n(&o["zone_miles"]) > miles.unwrap_or(f64::MAX) + 1e-6 {
                out.push(("bad.zone_miles", p(k)));
            }
        }
        if !l["set"].is_null() && find(&b["vessel"]["sets"], text(&l["set"])).is_none() {
            out.push(("error.gone", p("set")));
        }
        for k in ["arrived", "sailed"] {
            if let Some(t) = rec[k].as_i64() {
                if last.is_some_and(|before| t <= before) {
                    out.push(("bad.order", p(&format!("record/{k}"))));
                }
                last = Some(t);
            }
        }
        let before = if i > 0 { &legs[i - 1]["record"]["rob_out"] } else { &nothing };
        for (fuel, there) in rec["rob_in"].as_object().into_iter().flatten() {
            if before[fuel].as_f64().is_some_and(|from| from < n(there) - 1e-9) {
                out.push(("bad.rob_sea", p(&format!("record/rob_in/{fuel}"))));
            }
            if rec["rob_out"][fuel].as_f64().is_some_and(|left| left > n(there) + n(&rec["took"][fuel]["qty"]) + 1e-9) {
                out.push(("bad.rob", p(&format!("record/rob_out/{fuel}"))));
            }
        }
    }
}

/// Keeps the locked result: every rate grows or shrinks in the same proportion. The lock opens when that is not possible.
pub fn hold_lock(b: &mut Value, kind: &str, offhires: Option<&[Value]>, now: i64, notes: &mut Vec<Value>) {
    if b["lock"].is_null() {
        return;
    }
    let real = offhires.map(|offhires| Real { offhires, now });
    let k = calc(b, kind, real.as_ref());
    let value = n(&b["lock"]["value"]);
    let goal = if b["lock"]["what"] == "daily" { value * k.days - k.op_profit } else { value - k.profit };
    let net = k.net_freight();
    let grow = (net + goal) / net;
    if net <= 0.0 || grow < 0.0 || !grow.is_finite() {
        b["lock"] = Value::Null;
        notes.push(json!({ "key": "note.unlocked", "vars": {} }));
        return;
    }
    if (grow - 1.0).abs() > 1e-12 {
        scale_rates(b, grow);
    }
}

/// Multiplies what is paid for every cargo.
pub fn scale_rates(b: &mut Value, by: f64) {
    for c in list_mut(b, "cargo") {
        for k in ["rate", "total"] {
            if let Some(v) = c[k].as_f64() {
                c[k] = json!(v * by);
            }
        }
    }
}

/// Fills in the value a lock is set at.
pub fn begin_lock(b: &mut Value, kind: &str, offhires: Option<&[Value]>, now: i64) -> Out<()> {
    let real = offhires.map(|offhires| Real { offhires, now });
    let k = calc(b, kind, real.as_ref());
    if kind == "tc" || k.freight <= 0.0 || k.net_freight() <= 0.0 {
        return Err(user("bad.lock"));
    }
    let now = if b["lock"]["what"] == "daily" { k.daily().ok_or_else(|| user("bad.lock"))? } else { k.profit };
    if b["lock"]["value"].is_null() {
        b["lock"]["value"] = json!(now);
    }
    Ok(())
}

/// Checks the stops of a voyage together.
pub fn check_offhires(all: &[Value]) -> Out<()> {
    if offhire::overlaps(all) { Err(user("bad.overlap")) } else { Ok(()) }
}

/// What one of the main currency is worth in `to`.
pub fn factor(b: &Value, to: &str) -> Out<f64> {
    let rate = n(&b["rates"][to]["rate"]);
    if rate > 0.0 { Ok(1.0 / rate) } else { Err(user("bad.no_currency")) }
}

/// Another main currency: the numbers stay (`k` is 1), or each is worth `k` of the new one.
pub fn change_currency(b: &mut Value, to: &str, k: f64, convert: bool) -> Out<()> {
    let from = text(&b["currency"]).to_string();
    if convert {
        for (_, r) in b["rates"].as_object_mut().into_iter().flatten() {
            r["rate"] = json!(n(&r["rate"]) * k);
        }
        b["rates"][&from] = json!({ "rate": k, "date": b["rates"][to]["date"], "by": b["rates"][to]["by"].as_str().unwrap_or("hand") });
    }
    amounts(b, BODY, to, k);
    if let Some(r) = b["rates"].as_object_mut() {
        r.remove(to);
        if r.len() > 6 {
            return Err(user("error.too_many"));
        }
    }
    b["currency"] = json!(to);
    Ok(())
}

/// Cells that hold money of the main currency without saying so.
const PLAIN: [&str; 6] = ["rate", "total", "hire", "price", "extra", "value"];

pub fn amounts(v: &mut Value, s: &Shape, to: &str, k: f64) {
    match s {
        Shape::Money => {
            if v["cur"] == to {
                v["cur"] = Value::Null;
            } else if v.is_object() && v["cur"].is_null() {
                v["v"] = json!(n(&v["v"]) * k);
            }
        }
        Shape::Is(f) | Shape::May(f) if v.is_object() => {
            // What a port works in a day and a toll for a ton in SDR are no money of the sheet, but the price of one SDR is.
            let (port, toll) = (f.iter().any(|(k, _)| *k == "supply_in"), f.iter().any(|(k, _)| *k == "to"));
            for (key, s) in *f {
                let plain = *key == "sdr" || (PLAIN.contains(key) && !(*key == "rate" && (port || toll)));
                if plain && v[*key].is_number() {
                    v[*key] = json!(n(&v[*key]) * k);
                } else if *key == "prices" {
                    v[*key].as_object_mut().into_iter().flatten().for_each(|(_, p)| *p = json!(n(p) * k));
                } else if *key != "rates" {
                    amounts(&mut v[*key], s, to, k);
                }
            }
        }
        Shape::List(row, _) => v.as_array_mut().into_iter().flatten().for_each(|r| amounts(r, row, to, k)),
        Shape::By(row, _) => v.as_object_mut().into_iter().flatten().for_each(|(_, r)| amounts(r, row, to, k)),
        _ => {}
    }
}
