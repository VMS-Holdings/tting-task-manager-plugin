//! What-if questions about a sheet. Nothing is saved: each answer has the `sets` that would make it so.
use crate::calc::{self, Calc, Real, cargo_miles};
use crate::ctx::Ctx;
use crate::shape::{LOADABLE, Reading, TOLL, clean};
use crate::store::Doc;
use crate::toll;
use crate::val::{at, find, list_mut, n, rows, same, text};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

/// Rows of the sensitivity table on each side of what the sheet has.
const SIDE: i64 = 7;
/// How often a value is worked out again when the profit does not follow it in a straight line.
const TRIES: usize = 20;

struct Study<'a> {
    d: &'a Doc,
    now: i64,
}

/// What the answer changes, or why it cannot be applied.
type Sets = Result<Vec<Value>, &'static str>;

pub fn run(x: &Ctx, d: &Doc, a: &Value) -> Rpc {
    let s = Study { d, now: x.now };
    let (mut v, sets) = match text(&a["what"]) {
        "target" => s.target(a)?,
        "sensitivity" => s.sensitivity(a)?,
        "solve" => s.solve(a)?,
        "speed" => s.speed(a)?,
        "loadable" => s.loadable(a)?,
        "toll" => s.toll(a)?,
        _ => return Err(user("bad.path")),
    };
    v["seq"] = json!(d.seq);
    (v["sets"], v["why"]) = match sets {
        Ok(sets) if sets.is_empty() => (Value::Null, Value::Null),
        Ok(sets) => (json!(sets), Value::Null),
        Err(why) => (Value::Null, json!(why)),
    };
    Ok(v)
}

fn number(v: &Value) -> Out<Option<f64>> {
    if v.is_null() { Ok(None) } else { v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| user("bad.number")) }
}

fn all_qty(b: &Value) -> f64 {
    rows(&b["cargo"]).iter().map(|c| n(&c["qty"])).sum()
}

/// What is paid for a ton of the whole cargo.
fn mean_rate(b: &Value) -> f64 {
    let freight: f64 = rows(&b["cargo"]).iter().map(|c| c["total"].as_f64().unwrap_or(n(&c["qty"]) * n(&c["rate"]))).sum();
    let qty = all_qty(b);
    if qty > 0.0 { freight / qty } else { n(&b["cargo"][0]["rate"]) }
}

fn scale_qty(b: &mut Value, by: f64) {
    for c in list_mut(b, "cargo") {
        c["qty"] = json!(n(&c["qty"]) * by);
        list_mut(c, "splits").iter_mut().for_each(|s| s["qty"] = json!(n(&s["qty"]) * by));
    }
}

/// Puts one value into a sheet: with several cargoes every rate moves by the same amount, and every quantity in the same proportion.
fn put(b: &mut Value, of: &str, fuel: &str, value: f64) {
    match of {
        "hire" => b["hire"] = json!(value),
        "fuel" => b["prices"][fuel] = json!(value),
        "qty" => {
            let was = all_qty(b);
            if was > 0.0 {
                scale_qty(b, value / was);
            } else if let Some(c) = list_mut(b, "cargo").first_mut() {
                c["qty"] = json!(value);
            }
        }
        _ => {
            let more = value - mean_rate(b);
            let one = rows(&b["cargo"]).len() == 1;
            for c in list_mut(b, "cargo") {
                let qty = n(&c["qty"]);
                let was = c["total"].as_f64().filter(|_| qty > 0.0).map_or(n(&c["rate"]), |t| t / qty);
                c["rate"] = json!(if one { value } else { was + more });
                c["total"] = Value::Null;
            }
        }
    }
}

fn get(b: &Value, of: &str, fuel: &str) -> f64 {
    match of {
        "hire" => n(&b["hire"]),
        "fuel" => n(&b["prices"][fuel]),
        "qty" => all_qty(b),
        _ => mean_rate(b),
    }
}

impl Study<'_> {
    fn calc(&self, b: &Value) -> Calc {
        let real = Real { offhires: self.d.records().unwrap_or_default(), now: self.now };
        calc::calc(b, &self.d.kind, self.d.records().map(|_| &real))
    }

    fn with(&self, of: &str, fuel: &str, value: f64) -> Value {
        let mut b = self.d.body.clone();
        put(&mut b, of, fuel, value);
        b
    }

    /// The cells these analyses can change, in an order in which each may be written.
    fn sets(&self, b: &Value) -> Vec<Value> {
        let old = &self.d.body;
        let mut paths: Vec<String> = vec!["hire".into()];
        paths.extend(b["prices"].as_object().into_iter().flatten().map(|(f, _)| format!("prices/{f}")));
        for c in rows(&b["cargo"]) {
            let id = text(&c["id"]);
            paths.extend(rows(&c["splits"]).iter().map(|s| format!("cargo/{id}/splits/{}/qty", text(&s["id"]))));
            paths.extend([format!("cargo/{id}/qty"), format!("cargo/{id}/rate")]);
        }
        let mut out: Vec<Value> = paths.iter().filter(|p| !same(at(old, p), at(b, p))).map(|p| json!({ "path": p, "old": at(old, p), "new": at(b, p) })).collect();
        let rate = out.iter().any(|s| text(&s["path"]).ends_with("/rate"));
        if rate && !old["lock"].is_null() {
            out.insert(0, json!({ "path": "lock", "old": old["lock"], "new": null }));
        }
        out
    }

    /// The value at which the profit is `goal`. The profit follows most values in a straight line, so the first try is the answer.
    fn reach(&self, b: &Value, of: &str, fuel: &str, goal: f64) -> Option<f64> {
        let off = |v: f64| {
            let mut b = b.clone();
            put(&mut b, of, fuel, v);
            self.calc(&b).profit - goal
        };
        let mut p = get(b, of, fuel);
        let mut q = if p > 0.0 { p * 1.1 } else { 1.0 };
        let (mut fp, mut fq) = (off(p), off(q));
        for _ in 0..TRIES {
            if fp.abs() < 1e-7 {
                return Some(p);
            }
            let slope = (fq - fp) / (q - p);
            if !slope.is_finite() || slope.abs() < 1e-9 {
                break;
            }
            let next = p - fp / slope;
            // Below nothing the sheet has no meaning: there the straight line is all there is.
            if next < 0.0 && of == "qty" {
                return Some(next);
            }
            (q, fq) = (p, fp);
            p = next;
            fp = off(p);
        }
        (fp.abs() <= 1.0).then_some(p)
    }

    fn target(&self, a: &Value) -> Out<(Value, Sets)> {
        let (b, k) = (&self.d.body, self.calc(&self.d.body));
        let some_days = (k.days > 0.0).then_some(k.days);
        let total = match (number(&a["total"])?, number(&a["daily"])?) {
            (Some(t), _) => t,
            (None, Some(d)) => d * some_days.ok_or_else(|| user("bad.no_answer"))?,
            _ => return Err(user("bad.number")),
        };
        let by_miles = a["share"] == "miles";
        let fixed = |c: &Value| rows(&a["fixed"]).contains(&c["id"]);
        let share = |c: &Value| 1.0 - (n(&c["address"]) + n(&c["broker"]) + n(&c["tax"])) / 100.0;
        let free: Vec<&Value> = rows(&b["cargo"]).iter().filter(|c| !fixed(c)).collect();
        let weight = |c: &Value| if by_miles { cargo_miles(&k, c) } else { 1.0 };
        let kept: f64 = k.cargo.iter().zip(rows(&b["cargo"])).filter(|(_, c)| fixed(c)).map(|(o, c)| o.own.freight * share(c)).sum();
        let need = total - (k.profit - k.net_freight()) - kept;
        let over: f64 = free.iter().map(|c| n(&c["qty"]) * weight(c) * share(c)).sum();
        let mut why = None;
        if free.is_empty() {
            why = Some("bad.all_fixed");
        } else if by_miles && free.iter().any(|c| weight(c) <= 0.0) {
            why = Some("bad.no_share_miles");
        } else if over <= 0.0 {
            why = Some("bad.no_answer");
        }
        let mut then = b.clone();
        if why.is_none() {
            for c in list_mut(&mut then, "cargo").iter_mut().filter(|c| !fixed(c)) {
                c["rate"] = json!(need / over * weight(c));
                c["total"] = Value::Null;
            }
            if rows(&then["cargo"]).iter().any(|c| !fixed(c) && n(&c["rate"]) < 0.0) {
                why = Some("bad.negative");
            }
        }
        let known = why.is_none() || why == Some("bad.negative");
        let after = self.calc(&then);
        let lines: Vec<Value> = rows(&b["cargo"])
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let new = &after.cargo[i].own;
                let show = known || fixed(c);
                json!({ "id": c["id"], "qty": c["qty"], "rate": k.cargo[i].own.rate, "new_rate": if show { new.rate } else { None }, "revenue": show.then_some(new.freight), "fixed": fixed(c), "miles": cargo_miles(&k, c) })
            })
            .collect();
        let day = |v: f64| some_days.map(|d| v / d);
        let v = json!({ "now": { "profit": k.profit, "daily": day(k.profit) }, "target": { "total": total, "daily": day(total) }, "rows": lines, "profit": known.then_some(after.profit) });
        Ok((v, why.map_or_else(|| Ok(self.sets(&then)), Err)))
    }

    fn sensitivity(&self, a: &Value) -> Out<(Value, Sets)> {
        let kind = self.d.kind.as_str();
        let of = text(&a["of"]);
        let may: &[&str] = match kind {
            "tc" => &["hire", "fuel"],
            "relet" => &["rate", "qty"],
            _ => &["rate", "hire", "qty", "fuel"],
        };
        if !may.contains(&of) || (kind != "tc" && matches!(of, "rate" | "qty") && rows(&self.d.body["cargo"]).is_empty()) {
            return Err(user("bad.no_answer"));
        }
        let first = self.calc(&self.d.body).fuels.first().map(|f| f.fuel.clone()).unwrap_or_default();
        let fuel = a["fuel"].as_str().filter(|f| !f.is_empty()).map_or(first, String::from);
        let usual = match of {
            "rate" => 0.25,
            "hire" => 250.0,
            "qty" => 1000.0,
            _ => 10.0,
        };
        let step = number(&a["step"])?.unwrap_or(usual);
        if step <= 0.0 {
            return Err(user("bad.number"));
        }
        let base = get(&self.d.body, of, &fuel);
        let zero = self.reach(&self.d.body, of, &fuel, 0.0);
        let row = |value: f64, now: bool, zero: bool| {
            let b = self.with(of, &fuel, value);
            let k = self.calc(&b);
            json!({ "value": value, "qty": k.qty, "revenue": k.revenue, "hire": b["hire"], "daily": k.daily(), "opex": k.opex, "profit": k.profit, "now": now, "zero": zero })
        };
        let near = |v: f64| zero.is_some_and(|z| (z - v).abs() < step * 1e-6);
        let mut out: Vec<Value> = (-SIDE..=SIDE).map(|i| (i, base + i as f64 * step)).filter(|(_, v)| *v >= -1e-9).map(|(i, v)| row(v.max(0.0), i == 0, near(v))).collect();
        if let Some(z) = zero.filter(|z| *z >= 0.0 && !out.iter().any(|r| r["zero"] == true)) {
            let place = out.iter().position(|r| n(&r["value"]) > z).unwrap_or(out.len());
            out.insert(place, row(z, false, true));
        }
        let sets = match number(&a["pick"])? {
            Some(v) if v < 0.0 => Err("bad.negative"),
            Some(v) => Ok(self.sets(&self.with(of, &fuel, v))),
            None => Ok(vec![]),
        };
        Ok((json!({ "step": step, "rows": out, "zero": zero }), sets))
    }

    fn solve(&self, a: &Value) -> Out<(Value, Sets)> {
        let find = text(&a["find"]);
        if self.d.kind == "tc" || rows(&self.d.body["cargo"]).is_empty() || !["qty", "profit", "hire", "rate"].contains(&find) {
            return Err(user("bad.no_answer"));
        }
        let mut b = self.d.body.clone();
        for (f, p) in a["prices"].as_object().into_iter().flatten() {
            if number(p)?.is_some_and(|p| p < 0.0) {
                return Err(user("bad.range"));
            }
            b["prices"][f] = p.clone();
        }
        for of in ["qty", "rate", "hire"] {
            if let Some(v) = number(&a[of])?.filter(|_| of != find) {
                if v < 0.0 {
                    return Err(user("bad.range"));
                }
                if (v - get(&b, of, "")).abs() > 1e-9 {
                    put(&mut b, of, "", v);
                }
            }
        }
        let goal = number(&a["profit"])?;
        let found = if find == "profit" { Some(self.calc(&b).profit) } else { self.reach(&b, find, "", goal.unwrap_or(self.calc(&self.d.body).profit)) };
        let mut why = found.is_none().then_some("bad.no_answer");
        if let Some(v) = found.filter(|_| find != "profit") {
            if v < 0.0 {
                why = Some(if find == "qty" { "bad.no_answer" } else { "bad.negative" });
            } else {
                put(&mut b, find, "", v);
            }
        }
        let k = self.calc(&b);
        let shown = |of: &str| if of == find { found.filter(|_| why != Some("bad.no_answer")) } else { Some(get(&b, of, "")) };
        let result = json!({ "qty": shown("qty"), "profit": if find == "profit" || why.is_none() { Some(k.profit) } else { goal }, "hire": shown("hire"), "rate": shown("rate") });
        let over = k.loadable["tons"].as_f64().zip(k.qty).is_some_and(|(most, qty)| qty > most + 1e-6);
        let v = json!({ "value": result[find], "over_loadable": over, "result": result, "days": k.days, "daily": k.daily() });
        Ok((v, why.map_or_else(|| Ok(self.sets(&b)), Err)))
    }

    /// Every row sails with one set while in ballast and with one while laden.
    fn sailing(&self, ballast: &str, laden: &str) -> Value {
        let mut b = self.d.body.clone();
        if self.d.kind == "tc" {
            b["set"] = json!(ballast);
            return b;
        }
        let loaded = calc::laden(rows(&b["legs"]));
        let usual = b["set"].clone();
        for (l, full) in list_mut(&mut b, "legs").iter_mut().zip(loaded).skip(1) {
            let set = if full { laden } else { ballast };
            let now = if l["set"].is_null() { &usual } else { &l["set"] };
            if now != set || !l["speed"].is_null() {
                (l["set"], l["speed"]) = (json!(set), Value::Null);
            }
        }
        b
    }

    fn speed(&self, a: &Value) -> Out<(Value, Sets)> {
        let sets = rows(&self.d.body["vessel"]["sets"]);
        let tc = self.d.kind == "tc";
        let mut out = vec![];
        for p in sets {
            for q in sets.iter().filter(|q| !tc || q["id"] == p["id"]) {
                let k = self.calc(&self.sailing(text(&p["id"]), text(&q["id"])));
                out.push(json!({ "ballast": p["id"], "laden": q["id"], "ballast_name": p["name"], "laden_name": q["name"], "days": k.days, "bunker": k.costs.bunker, "daily": k.daily(), "profit": k.profit, "best": false }));
            }
        }
        if let Some(best) = out.iter_mut().max_by(|a, b| n(&a["profit"]).total_cmp(&n(&b["profit"]))) {
            best["best"] = json!(true);
        }
        let pick = rows(&a["pick"]);
        let mut change = vec![];
        if let [p, q] = pick {
            if [p, q].iter().any(|s| find(&self.d.body["vessel"]["sets"], text(s)).is_none()) {
                return Err(user("error.gone"));
            }
            let (old, new) = (&self.d.body, self.sailing(text(p), text(q)));
            if tc && old["set"] != new["set"] {
                change.push(json!({ "path": "set", "old": old["set"], "new": new["set"] }));
            }
            for (l, m) in rows(&old["legs"]).iter().zip(rows(&new["legs"])) {
                for key in ["set", "speed"].into_iter().filter(|k| !same(&l[*k], &m[*k])) {
                    change.push(json!({ "path": format!("legs/{}/{key}", text(&l["id"])), "old": l[key], "new": m[key] }));
                }
            }
        }
        Ok((json!({ "rows": out, "one_set": sets.len() < 2 }), Ok(change)))
    }

    fn loadable(&self, a: &Value) -> Out<(Value, Sets)> {
        let mut b = self.d.body.clone();
        if !a["loadable"].is_null() {
            b["loadable"] = clean(LOADABLE, &a["loadable"], &mut Reading { tz: "", notes: vec![] })?;
        }
        let v = self.calc(&b).loadable;
        let sets = match v["tons"].as_f64() {
            Some(t) if self.d.kind != "tc" && !rows(&b["cargo"]).is_empty() => {
                put(&mut b, "qty", "", t);
                Ok(self.sets(&b))
            }
            _ => Err("bad.no_answer"),
        };
        Ok((v, sets))
    }

    fn toll(&self, a: &Value) -> Out<(Value, Sets)> {
        let b = &self.d.body;
        let leg = find(&b["legs"], text(&a["leg"])).ok_or_else(|| user("error.gone"))?;
        let given = clean(TOLL, if a["toll"].is_null() { &leg["charge"]["toll"] } else { &a["toll"] }, &mut Reading { tz: "", notes: vec![] })?;
        Ok(match toll::work_out(&given, b, leg) {
            Some(t) => {
                let old = &leg["charge"]["toll"];
                let sets = if same(old, &given) { vec![] } else { vec![json!({ "path": format!("legs/{}/charge/toll", text(&leg["id"])), "old": old, "new": given })] };
                (json!({ "rows": t.rows, "tons": t.tons, "tons_from": t.from, "total": t.total }), Ok(sets))
            }
            None => (json!({ "rows": [], "tons": null, "tons_from": null, "total": null }), Err("bad.no_answer")),
        })
    }
}
