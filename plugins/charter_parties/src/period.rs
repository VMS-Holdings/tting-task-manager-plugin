//! When a time charter begins and ends: delivery, redelivery, the earliest and the latest day, options, rows of hire and notices.
use crate::clock::{self, DAY};
use crate::doc::{find, rows, text};
use crate::num::{Frac, frac};
use plugin_kit::serde_json::{Map, Value, json};

/// Digits of a number of days.
pub const DAYS: u32 = 6;

/// The dates the rest is calculated from.
#[derive(Debug, Clone, Default)]
pub struct Span {
    pub start: Option<i64>,
    pub start_by: Option<&'static str>,
    pub end: Option<i64>,
    pub end_by: Option<&'static str>,
    pub first: Option<i64>,
    pub last: Option<i64>,
    pub est: Option<i64>,
    /// The person wrote the estimate, for want of a period.
    pub est_own: bool,
    pub why: Option<&'static str>,
}

pub struct Ext {
    pub id: String,
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub state: String,
    /// Why it cannot be exercised now.
    pub why: Option<&'static str>,
}

pub struct Row {
    pub id: String,
    pub from: i64,
    pub to: i64,
    /// The person's own start is not the delivery.
    pub differs: bool,
}

/// Minutes in a number of days, down.
pub fn minutes(days: Frac) -> i64 {
    i64::try_from((days * Frac::int(DAY.into())).floor()).unwrap_or(0)
}

pub fn days(from: i64, to: i64) -> Frac {
    Frac::new((to - from).into(), DAY.into())
}

fn after(at: i64, n: Frac, unit: &str) -> i64 {
    if unit == "month" { clock::add_months(at, u32::try_from(n.floor()).unwrap_or(0)) } else { at.saturating_add(minutes(n)) }
}

fn known(port: &Value) -> (Option<i64>, Option<&'static str>) {
    ["act", "proj", "est"].into_iter().find_map(|k| clock::at(&port[k]).map(|m| (Some(m), Some(k)))).unwrap_or_default()
}

pub fn options(doc: &Value, start: Option<i64>) -> Vec<Ext> {
    let p = &doc["period"];
    let mut next = start.zip(frac(&p["max"]).filter(|n| !n.is_zero())).map(|(s, n)| after(s, n, text(p, "max_unit")));
    let mut before = true;
    let mut out = vec![];
    for r in rows(doc, "extensions") {
        let from = if r["own_start"] == true { clock::at(&r["start"]) } else { next };
        let length = frac(&r["n"]).filter(|n| !n.is_zero());
        let to = if r["own_end"] == true { clock::at(&r["end"]) } else { from.zip(length).map(|(s, n)| after(s, n, text(r, "unit"))) };
        let state = text(r, "state").to_string();
        let why = if !before {
            Some("error.option_order")
        } else if from.zip(to).is_none_or(|(a, b)| b <= a) {
            Some("error.option_start")
        } else {
            None
        };
        before = before && state == "used";
        if to.is_some() {
            next = to;
        }
        out.push(Ext { id: text(r, "id").into(), start: from, end: to, state, why });
    }
    out
}

pub fn span(doc: &Value) -> Span {
    let p = &doc["period"];
    let (start, start_by) = known(&doc["delivery"]);
    let used = options(doc, start).into_iter().rfind(|x| x.state == "used").and_then(|x| x.end);
    let tolerance = |key: &str| frac(&p[key]).map_or(0, minutes);
    let min = used.or_else(|| start.zip(frac(&p["min"])).map(|(s, n)| after(s, n, text(p, "min_unit"))));
    let max = used.or_else(|| start.zip(frac(&p["max"]).filter(|n| !n.is_zero())).map(|(s, n)| after(s, n, text(p, "max_unit"))));
    let first = if p["first_lock"] == true { clock::at(&p["first"]) } else { min.map(|m| (m - tolerance("less")).max(start.unwrap_or(i64::MIN))) };
    let last = if p["last_lock"] == true { clock::at(&p["last"]) } else { max.map(|m| m + tolerance("more")) };
    let est = match text(p, "basis") {
        "min" => first,
        "min_net" => min,
        "mid" => first.zip(last).map(|(a, b)| (a + b).div_euclid(2)),
        "custom" => start.zip(frac(&p["basis_days"])).map(|(s, n)| s + minutes(n)),
        "option" => used,
        _ => last,
    };
    let why = match (est, start, text(p, "basis")) {
        (Some(_), ..) => None,
        (_, _, "option") => Some("why.basis_option"),
        (_, None, _) => Some("why.basis_start"),
        _ => Some("why.basis_period"),
    };
    let typed = clock::at(&doc["redelivery"]["est"]);
    let shown = est.or(typed);
    let (end, end_by) = ["act", "proj"].into_iter().find_map(|k| clock::at(&doc["redelivery"][k]).map(|m| (Some(m), Some(k)))).unwrap_or((shown, shown.map(|_| "est")));
    Span { start, start_by, end, end_by, first, last, est: shown, est_own: est.is_none() && typed.is_some(), why }
}

/// From when to when each row of hire counts. A day the person did not write follows the delivery, the option or the row after it.
pub fn hire(doc: &Value, s: &Span) -> Vec<Row> {
    let all = rows(doc, "hire");
    let Some(start) = s.start else { return vec![] };
    let exts = options(doc, s.start);
    let ext = |r: &Value| r["ext"].as_str().and_then(|id| exts.iter().find(|x| x.id == id)).and_then(|x| x.start);
    let own = |r: &Value, flag: &str, key: &str| if r[flag] == true { clock::at(&r[key]) } else { None };
    let from = |r: &Value| own(r, "own_from", "from").or_else(|| ext(r));
    let open = s.last.or(s.end);
    let mut out: Vec<Row> = vec![];
    for (i, r) in all.iter().enumerate() {
        let to = own(r, "own_to", "to");
        // A blank start follows the row before it, unless that row only ends because hire does or a later one begins, and nothing
        // counts from the delivery yet.
        let bare = i > 0 && own(&all[i - 1], "own_to", "to").is_none() && !all[..i].iter().any(|x| from(x).is_none()) && !all.iter().any(|x| from(x).is_some_and(|f| f <= start));
        let a = from(r).unwrap_or_else(|| out.last().map(|p| p.to).filter(|a| !bare && to.is_none_or(|to| *a < to)).unwrap_or(start));
        // The next start by date, wherever its row stands. Of two rows that begin together the later one counts.
        let next = all.iter().enumerate().filter(|(k, _)| *k != i).filter_map(|(k, x)| from(x).filter(|f| *f > a || (*f == a && k > i))).min();
        let Some(b) = to.or(next).or(open) else { continue };
        out.push(Row { id: text(r, "id").into(), from: a, to: b.max(a), differs: false });
    }
    out.sort_by_key(|r| r.from);
    if let Some(first) = out.first_mut() {
        first.differs = first.from != start;
    }
    out
}

/// The moment (or only the day) of a notice.
pub fn notice(doc: &Value, s: &Span, r: &Value) -> (Option<String>, Option<i64>) {
    let which = text(r, "at");
    let follow = text(&doc["follow"], which);
    let kept = r["date"].as_str().map(String::from);
    let days = r["days"].as_i64();
    if kept.is_some() && (days.is_none() || !r["sent"].is_null() || follow == "off") {
        return (kept, None);
    }
    let base = match (which, follow) {
        ("delivery", "act") => s.start,
        ("delivery", _) => clock::at(&doc["delivery"]["est"]),
        (_, "act") => s.end,
        _ => s.est,
    };
    let at = base.zip(days).map(|(b, n)| b - n * DAY);
    (at.map(|m| clock::show_day(clock::day_of(m))), at)
}

fn hours(a: Option<i64>, b: Option<i64>) -> Value {
    a.zip(b).map_or(Value::Null, |(a, b)| json!(crate::num::money(Frac::new((a - b).into(), 60).round(2), 2)))
}

/// The dates of a time charter for the screen, without the installments.
pub fn json(doc: &Value, s: &Span) -> Value {
    let real = |port: &str| clock::at(&doc[port]["act"]).or_else(|| clock::at(&doc[port]["proj"]));
    let hire: Map<String, Value> = hire(doc, s)
        .into_iter()
        .map(|r| (r.id, json!({ "from": clock::show(r.from), "to": clock::show(r.to), "days": days(r.from, r.to).text(DAYS), "note": r.differs.then_some("differs") })))
        .collect();
    let comms: Map<String, Value> = rows(doc, "comms").iter().map(|r| (text(r, "id").into(), json!({ "unit": comm_unit("tc", r) }))).collect();
    let notices: Map<String, Value> = rows(doc, "notices")
        .iter()
        .map(|r| {
            let (date, at) = notice(doc, s, r);
            (text(r, "id").into(), json!({ "date": date, "at": clock::wide(at) }))
        })
        .collect();
    let exts: Map<String, Value> = options(doc, s.start)
        .into_iter()
        .map(|x| (x.id, json!({ "start": clock::wide(x.start), "end": clock::wide(x.end), "can": x.why.is_none() && x.state == "open", "why": x.why })))
        .collect();
    let gap = |r: &Value, a: &str, b: &str| frac(&r[a]).zip(frac(&r[b])).map(|(a, b)| crate::num::money((b - a).round(3), 3));
    let fuels: Map<String, Value> =
        rows(doc, "fuels").iter().map(|r| (text(r, "id").into(), json!({ "del_diff": gap(r, "del_est", "del_act"), "red_diff": gap(r, "red_est", "red_act") }))).collect();
    json!({
        "start": clock::wide(s.start), "end": clock::wide(s.end), "start_by": s.start_by, "end_by": s.end_by, "first": clock::wide(s.first), "last": clock::wide(s.last),
        "est": clock::wide(s.est), "est_own": s.est_own, "basis_why": s.why,
        "diff": { "delivery": hours(clock::at(&doc["delivery"]["est"]), real("delivery")), "redelivery": hours(s.est, real("redelivery")) },
        "days": s.start.zip(s.end).filter(|(a, b)| b > a).map(|(a, b)| days(a, b).text(DAYS)), "hire": hire, "comms": comms, "notices": notices, "exts": exts, "fuels": fuels,
    })
}

/// What a commission is counted in when nobody said so: a rate up to 25 is a percentage.
pub fn comm_unit(kind: &str, r: &Value) -> &'static str {
    match r["unit"].as_str() {
        Some("pct") => "pct",
        Some("day") => "day",
        Some("lump") => "lump",
        _ if frac(&r["rate"]).is_none_or(|n| n <= Frac::int(25)) => "pct",
        _ if kind == "tc" => "day",
        _ => "lump",
    }
}

/// What exercising an option would do. The terms after it, and what it changed.
pub fn exercise(doc: &Value, id: &str, told: &str) -> Result<Value, &'static str> {
    let exts = options(doc, known(&doc["delivery"]).0);
    let ext = exts.iter().find(|x| x.id == id).ok_or("error.gone")?;
    if ext.state == "used" {
        return Err("error.option_used");
    }
    if let Some(why) = ext.why {
        return Err(why);
    }
    let (Some(start), Some(row)) = (ext.start, find(doc, "extensions", id)) else { return Err("error.option_start") };
    let mut out = doc.clone();
    let mut cuts = vec![];
    for h in out["hire"].as_array_mut().into_iter().flatten() {
        if h["own_to"] == true && clock::at(&h["to"]).is_some_and(|to| to > start) {
            cuts.push(json!({ "id": h["id"], "to": h["to"] }));
            h["to"] = json!(clock::show(start));
        }
    }
    let kept = json!({ "basis": doc["period"]["basis"], "cuts": cuts, "start": clock::show(start) });
    let mut n = 1;
    while find(doc, "hire", &format!("x{n}")).is_some() {
        n += 1;
    }
    let line = json!({ "id": format!("x{n}"), "rate": row["rate"], "unit": row["rate_unit"], "from": null, "to": null, "own_from": false, "own_to": false, "note": "", "ext": id });
    if let Some(all) = out["hire"].as_array_mut() {
        all.push(line);
    }
    out["period"]["basis"] = json!("option");
    for x in out["extensions"].as_array_mut().into_iter().flatten().filter(|x| x["id"] == *id) {
        x["state"] = json!("used");
        x["told"] = json!(told);
        x["kept"] = kept.clone();
    }
    Ok(out)
}

/// Takes an exercised option back. The caller has looked that no handled installment lies in it.
pub fn take_back(doc: &Value, id: &str) -> Result<Value, &'static str> {
    let row = find(doc, "extensions", id).ok_or("error.gone")?;
    let later = rows(doc, "extensions").iter().skip_while(|x| x["id"] != *id).skip(1).any(|x| x["state"] == "used");
    if later {
        return Err("error.option_later");
    }
    let kept = row["kept"].clone();
    let mut out = doc.clone();
    if let Some(all) = out["hire"].as_array_mut() {
        all.retain(|h| h["ext"] != *id);
        for cut in kept["cuts"].as_array().into_iter().flatten() {
            for h in all.iter_mut().filter(|h| h["id"] == cut["id"] && h["to"] == kept["start"]) {
                h["to"] = cut["to"].clone();
            }
        }
    }
    let earlier = rows(&out, "extensions").iter().take_while(|x| x["id"] != *id).any(|x| x["state"] == "used");
    if out["period"]["basis"] == "option" && !earlier {
        out["period"]["basis"] = kept["basis"].as_str().filter(|b| *b != "option").map_or_else(|| json!("max"), |b| json!(b));
    }
    for x in out["extensions"].as_array_mut().into_iter().flatten().filter(|x| x["id"] == *id) {
        x["state"] = json!("open");
        x["told"] = Value::Null;
        x["kept"] = Value::Null;
    }
    Ok(out)
}
