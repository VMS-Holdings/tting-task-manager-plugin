//! Lanes of bars over time: laycans by port, installments by charter, and ships by who has them.
use crate::cargo::{self, laycan};
use crate::clock::{self, DAY};
use crate::doc::text;
use crate::hire::Hire;
use crate::period;
use crate::store::{self, All, Cut, Rec};
use crate::view::title;
use chrono::NaiveDate;
use plugin_kit::App;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::BTreeMap;

const YEARS: i64 = 3 * 366;

struct Lane {
    key: String,
    name: String,
    sub: String,
    bars: Vec<Value>,
    back: Vec<Value>,
}

struct Window {
    from: i64,
    to: i64,
    /// The nearest day with something, for when the window is empty.
    near: Option<i64>,
}

impl Window {
    fn shows(&mut self, a: i64, b: i64) -> bool {
        if a < self.to && b > self.from {
            return true;
        }
        let away = |m: i64| if m >= self.to { m - self.to } else { self.from - m };
        let edge = if a >= self.to { a } else { b };
        if self.near.is_none_or(|n| away(edge) < away(n)) {
            self.near = Some(edge);
        }
        false
    }
}

fn bar(key: String, r: Option<&Rec>, a: i64, b: i64, what: &str, text_: String) -> Value {
    json!({ "key": key, "contract": r.map(|r| r.id), "turn": null, "from": clock::show(a), "to": clock::show(b), "text": text_, "state": null, "status": r.map(|r| r.status.clone()), "firm": r.is_none_or(|r| r.firm),
        "no": r.map_or("", |r| &r.no), "party": r.map_or("", |r| text(&r.doc, "party")), "amount": null, "currency": null, "over": false, "what": what })
}

fn wanted(v: &Value, mine: &str) -> bool {
    match v {
        Value::String(s) => s.is_empty() || s == mine,
        Value::Array(a) => a.is_empty() || a.iter().any(|x| x == mine),
        _ => true,
    }
}

pub fn read(app: &App, args: &Value) -> Out<Value> {
    let today = clock::today();
    let day = |key: &str, or: NaiveDate| match args[key].as_str() {
        Some(d) => clock::day(d.get(..10).unwrap_or(d)).ok_or_else(|| user("bad.date")),
        None => Ok(or),
    };
    let from = day("from", clock::plus(today, -30))?;
    let to = day("to", clock::plus(from, 120))?;
    if to < from || (to - from).num_days() > YEARS {
        return Err(user("error.schedule_long"));
    }
    let mut w = Window { from: clock::start_of(from), to: clock::start_of(to) + DAY, near: None };
    let all = store::all(app)?;
    let lanes = match args["what"].as_str() {
        Some("hire") => hire(&all, args, &mut w),
        Some("vessels") => vessels(&all, &mut w),
        Some("laycan") | None => laycans(&all, args, &mut w),
        _ => return Err(user("error.failed")),
    };
    let near = if lanes.is_empty() { w.near.map(|m| clock::show_day(clock::day_of(m))) } else { None };
    let lanes: Vec<Value> = lanes.into_iter().map(|l| json!({ "key": l.key, "name": l.name, "sub": l.sub, "bars": l.bars, "back": l.back })).collect();
    Ok(json!({ "today": clock::show_day(today), "lanes": lanes, "near": near }))
}

fn laycans(all: &All, args: &Value, w: &mut Window) -> Vec<Lane> {
    let mut lanes: BTreeMap<(bool, String), Lane> = BTreeMap::new();
    for r in all.charters().filter(|r| r.kind != "coa" && !r.dead() && wanted(&args["status"], &r.status) && wanted(&args["side"], &r.side)) {
        let (Some(a), Some(b)) = laycan(&r.doc) else { continue };
        if !w.shows(a, b + 1) {
            continue;
        }
        let port = if r.kind == "tc" { text(&r.doc["delivery"], "port") } else { cargo::port(&r.doc, "load") }.trim();
        let mut x = bar(format!("l{}", r.id), Some(r), a, b, "laycan", title(&r.kind, &r.doc));
        // The laycan as it was agreed, when it was narrowed.
        let whole = (&r.doc["laycan"]["from"], &r.doc["laycan"]["to"]);
        if !r.doc["laycan"]["narrow_from"].is_null() || !r.doc["laycan"]["narrow_to"].is_null() {
            x["whole"] = json!({ "from": whole.0, "to": whole.1 });
        }
        let key = port.to_lowercase();
        lanes.entry((key.is_empty(), key.clone())).or_insert_with(|| Lane { key, name: port.into(), sub: String::new(), bars: vec![], back: vec![] }).bars.push(x);
    }
    sorted(lanes.into_values().collect())
}

fn sorted(mut lanes: Vec<Lane>) -> Vec<Lane> {
    for l in &mut lanes {
        l.bars.sort_by(|a, b| (a["from"].as_str(), a["to"].as_str()).cmp(&(b["from"].as_str(), b["to"].as_str())));
    }
    lanes
}

fn hire(all: &All, args: &Value, w: &mut Window) -> Vec<Lane> {
    let mut out = vec![];
    for r in all.charters().filter(|r| r.kind == "tc" && !r.dead() && r.status != "subjects" && wanted(&args["side"], &r.side)) {
        let h = Hire::new(&r.doc, &period::span(&r.doc), store::rules(&all.settings));
        let mut bars = vec![];
        for (n, &(a, b)) in h.turns.iter().enumerate() {
            let mark = all.marks(r.id).iter().find(|m| m.n == n as i64 + 1);
            let state = mark.map_or_else(|| h.state(n).0, |m| m.state.as_str());
            if !wanted(&args["state"], state) || !w.shows(a, b) {
                continue;
            }
            let cuts: Vec<&Cut> = all.cuts(r.id).iter().filter(|c| c.n == n as i64 + 1).collect();
            let mut x = bar(format!("t{}-{}", r.id, n + 1), Some(r), a, b, "turn", String::new());
            x["turn"] = json!(n + 1);
            x["state"] = json!(state);
            x["amount"] = json!(h.total(n, mark, &cuts));
            x["currency"] = r.doc["currency"].clone();
            bars.push(x);
        }
        if let Some((a, b)) = h.gap().filter(|_| wanted(&args["state"], "gap")) && w.shows(a, b) {
            bars.push(bar(format!("g{}", r.id), Some(r), a, b, "gap", String::new()));
        }
        if !bars.is_empty() {
            out.push(Lane { key: r.id.to_string(), name: text(&r.doc, "vessel").into(), sub: text(&r.doc, "party").into(), bars, back: vec![] });
        }
    }
    out
}

/// Parts of `whole` that no span covers.
fn free(whole: (i64, i64), taken: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut taken = taken.to_vec();
    taken.sort_unstable();
    let mut at = whole.0;
    let mut out = vec![];
    for (a, b) in taken {
        if a > at && at < whole.1 {
            out.push((at, a.min(whole.1)));
        }
        at = at.max(b);
    }
    if at < whole.1 {
        out.push((at, whole.1));
    }
    out
}

fn vessels(all: &All, w: &mut Window) -> Vec<Lane> {
    let mut ships: BTreeMap<String, Vec<(&Rec, i64, i64)>> = BTreeMap::new();
    for r in all.charters().filter(|r| r.kind == "tc" && !r.dead()) {
        let s = period::span(&r.doc);
        let key = store::ship_key(text(&r.doc, "vessel"));
        if let (Some(a), Some(b), false) = (s.start, s.end, key.is_empty()) && a < b {
            ships.entry(key).or_default().push((r, a, b));
        }
    }
    let mut out = vec![];
    for (key, all) in ships {
        let ins: Vec<_> = all.iter().filter(|x| x.0.side == "in").collect();
        let outs: Vec<_> = all.iter().filter(|x| x.0.side == "out").collect();
        let have = merged(ins.iter().map(|x| (x.1, x.2)).collect());
        let mut lane = Lane { key: key.clone(), name: store::plain_ship(text(&all[0].0.doc, "vessel")).into(), sub: String::new(), bars: vec![], back: vec![] };
        for (r, a, b) in &ins {
            if w.shows(*a, *b) {
                lane.back.push(bar(format!("i{}", r.id), Some(r), *a, *b, "in", text(&r.doc, "party").into()));
            }
            for x in period::options(&r.doc, period::span(&r.doc).start).into_iter().filter(|x| x.state == "open") {
                if let Some((p, q)) = x.start.zip(x.end).filter(|(p, q)| p < q) && w.shows(p, q) {
                    lane.bars.push(bar(format!("x{}-{}", r.id, x.id), Some(r), p, q, "ext", String::new()));
                }
            }
        }
        for (r, a, b) in &outs {
            if w.shows(*a, *b) {
                let mut x = bar(format!("o{}", r.id), Some(r), *a, *b, "out", text(&r.doc, "party").into());
                // A ship nobody hired in is taken for the person's own.
                let beyond = if have.is_empty() { vec![] } else { free((*a, *b), &have) };
                x["over"] = json!(!beyond.is_empty());
                x["beyond"] = beyond.iter().map(|(a, b)| json!({ "from": clock::show(*a), "to": clock::show(*b) })).collect();
                lane.bars.push(x);
            }
        }
        let taken: Vec<(i64, i64)> = outs.iter().map(|x| (x.1, x.2)).collect();
        for whole in &have {
            for (a, b) in free(*whole, &taken) {
                if w.shows(a, b) {
                    let mut x = bar(format!("f{key}-{a}"), None, a, b, "free", String::new());
                    x["days"] = json!((b - a).div_euclid(DAY));
                    lane.bars.push(x);
                }
            }
        }
        if !(lane.bars.is_empty() && lane.back.is_empty()) {
            out.push(lane);
        }
    }
    sorted(out)
}

fn merged(mut all: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    all.sort_unstable();
    let mut out: Vec<(i64, i64)> = vec![];
    for (a, b) in all {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}
