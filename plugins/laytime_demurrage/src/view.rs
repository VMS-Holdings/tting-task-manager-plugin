//! What the screen and the tools are shown of a calculation.
use crate::calc::{self, Cause, Cut, Estimate, Kind, Overlap, PortOut, Row, Settled, Sum, Total};
use crate::doc::{Case, Port, list, text, title};
use crate::num::{Frac, at_text, day_text, dec_text, digits, DAY};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db};

/// Names offered while typing.
const KNOWN: usize = 200;

pub fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Demurrage => "demurrage",
        Kind::Despatch => "despatch",
        Kind::Even => "even",
    }
}

fn cause(c: Option<Cause>) -> Option<&'static str> {
    c.map(|c| match c {
        Cause::Term => "term",
        Cause::Holiday => "holiday",
        Cause::Worked => "worked",
    })
}

fn when(t: Option<i64>) -> Option<String> {
    t.map(at_text)
}

pub fn sum(s: &Sum) -> Value {
    json!({
        "allowed": s.allowed, "allowed_auto": s.allowed_auto, "used": s.used, "left": s.left, "days": s.left.map(|l| calc::days(l.abs()).text()),
        "kind": s.kind.map(kind), "amount": s.amount, "rate": s.rate.map(dec_text), "start": when(s.start), "start_auto": when(s.start_auto), "start_by": s.start_by,
        "dem_at": when(s.dem_at), "running": s.running, "upto": when(s.upto), "forecast": when(s.forecast), "problem": s.problem, "warn": s.warn,
    })
}

pub fn total(t: &Total) -> Value {
    with(sum(&t.sum), json!({ "dem": t.dem, "des": t.des, "uncapped": t.uncapped, "capped": t.uncapped.is_some(), "agreed": t.agreed, "gap": t.gap }))
}

pub fn with(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}

fn mark(port: &str, mark: &str, at: i64) -> Value {
    let t = at_text(at);
    json!({ "port": port, "mark": mark, "at": t, "from": t, "to": t, "count": false, "pct": 0, "own": false, "split": null, "records": [], "why": "", "cause": null, "holiday": "",
        "used": 0, "late": false, "over": false, "begins": null })
}

fn row(p: &Port, r: &Row) -> Value {
    let records: Vec<&str> = r.records.iter().map(|i| p.records[*i].id.as_str()).collect();
    json!({ "port": p.id, "mark": null, "at": null, "from": at_text(r.from), "to": at_text(r.to), "count": r.pct > 0, "pct": r.pct, "own": r.own, "split": r.split, "records": records,
        "why": r.why, "cause": cause(r.cause), "holiday": r.holiday, "used": r.used, "late": r.late, "over": r.over, "begins": when(r.begins) })
}

/// The timetable of ports that follow each other. `joined`: one laytime that stops and goes on.
pub fn rows(case: &Case, outs: &[PortOut], ports: &[usize], joined: bool) -> Vec<Value> {
    let there: Vec<usize> = ports.iter().copied().filter(|i| outs[*i].sum.start.is_some()).collect();
    let mut all = vec![];
    for (n, &i) in there.iter().enumerate() {
        let (p, o) = (&case.ports[i], &outs[i]);
        let first = !joined || n == 0;
        all.extend(o.sum.start.map(|t| mark(&p.id, if first { "start" } else { "again" }, t)));
        all.extend(o.rows.iter().map(|r| row(p, r)));
        let last = !joined || n + 1 == there.len();
        all.extend(o.end.map(|t| mark(&p.id, if last { "end" } else { "stop" }, t)));
    }
    all
}

fn cut(p: &Port, c: &Cut) -> Value {
    let record = c.record.map(|i| &p.records[i]);
    json!({ "record": record.map(|r| &r.id), "kind": record.map(|r| &r.kind), "from": at_text(c.from), "to": at_text(c.to), "length": (c.to - c.from) * 100, "pct": c.pct, "why": c.why,
        "cause": cause(c.cause), "holiday": c.holiday, "cut": c.cut, "used": c.used })
}

fn overlap(p: &Port, o: &Overlap) -> Value {
    json!({ "from": at_text(o.from), "to": at_text(o.to), "a": p.records[o.a].id, "b": p.records[o.b].id, "pct": o.pct })
}

fn estimate(e: &Estimate) -> Value {
    let days = |f: Option<Frac>| f.map(Frac::text);
    json!({ "allowed_days": days(e.allowed), "actual_days": days(e.actual), "holidays": days(e.holidays), "saved": days(e.saved), "kind": e.kind.map(kind), "amount": e.amount,
        "work": days(e.actual), "idle": days(e.idle), "stay": days(e.stay), "problem": e.problem })
}

pub fn shown_title(env: &Env, doc: &Value) -> String {
    Some(title(doc)).filter(|t| !t.is_empty()).unwrap_or_else(|| env.texts.t(&env.lang, "list.untitled", &[]))
}

pub fn view(c: &Connection, env: &Env, id: i64, v: i64, sample: bool, doc: &Value) -> Out<Value> {
    let case = Case::of(doc);
    let Settled { ports, pools, total: all } = calc::run(&case);
    let est = calc::estimate(&case);
    let port = |(i, o): (usize, &PortOut)| {
        let p = &case.ports[i];
        let more = json!({ "rows": rows(&case, &ports, &[i], false), "cuts": o.cuts.iter().map(|x| cut(p, x)).collect::<Vec<_>>(),
            "overlaps": o.overlaps.iter().map(|x| overlap(p, x)).collect::<Vec<_>>(), "out": o.out });
        (p.id.clone(), with(sum(&o.sum), more))
    };
    let pool = |(p, o): (&crate::doc::Pool, &calc::PoolOut)| {
        let ids: Vec<&String> = o.ports.iter().map(|i| &case.ports[*i].id).collect();
        (p.id.clone(), with(sum(&o.sum), json!({ "rows": rows(&case, &ports, &o.ports, o.reversible), "ports": ids, "mixed": o.mixed })))
    };
    let undo = |redo: i64| db::count(c, "SELECT count(*) FROM history WHERE calc = ?1 AND redo = ?2", (id, redo));
    Ok(json!({
        "calc": with(doc.clone(), json!({ "id": id, "v": v, "sample": sample })),
        "title": shown_title(env, doc),
        "digits": case.digits,
        "undo": undo(0)?,
        "redo": undo(1)?,
        "ports": ports.iter().enumerate().map(port).collect::<Map<_, _>>(),
        "pools": case.pools.iter().zip(&pools).map(pool).collect::<Map<_, _>>(),
        "total": total(&all),
        "estimate": {
            "ports": case.ports.iter().zip(&est.ports).map(|(p, e)| (p.id.clone(), estimate(e))).collect::<Map<_, _>>(),
            "pools": case.pools.iter().zip(&est.pools).map(|(p, e)| (p.id.clone(), estimate(e))).collect::<Map<_, _>>(),
            "total": estimate(&est.total),
        },
        "known": { "vessels": known(c, "vessel")?, "parties": known(c, "party")? },
    }))
}

fn known(c: &Connection, column: &str) -> Out<Vec<String>> {
    Ok(db::all(c, &format!("SELECT {column} FROM calcs WHERE {column} <> '' GROUP BY {column} ORDER BY max(updated_at) DESC LIMIT ?1"), [KNOWN as i64], |r| r.get(0))?)
}

/// What the list, the widget and `laytime_results` need, kept beside the document so that none of them counts again.
pub fn brief(doc: &Value) -> Value {
    let case = Case::of(doc);
    let Settled { ports, pools, total: t } = calc::run(&case);
    let ended = ports.iter().map(|p| p.end).collect::<Option<Vec<i64>>>().and_then(|e| e.into_iter().max());
    let docs = list(doc, "ports");
    let running: Vec<Value> = ports
        .iter()
        .enumerate()
        .filter(|(_, o)| o.sum.running)
        .map(|(i, o)| {
            // In a pool demurrage may have begun in a port before this one.
            let before = pools.iter().find(|p| p.ports.contains(&i)).and_then(|p| p.sum.dem_at).filter(|t| o.sum.start.is_some_and(|s| *t <= s));
            json!({ "port": docs[i]["id"], "port_name": docs[i]["name"], "tz": docs[i]["tz"], "dem_at": when(before.or(o.sum.dem_at).or(o.sum.forecast)) })
        })
        .collect();
    let s = &t.sum;
    json!({
        "ports": docs.iter().map(|p| json!({ "kind": p["kind"], "name": p["name"] })).collect::<Vec<_>>(),
        "ended": ended.map(|e| day_text(e.div_euclid(DAY))), "running": s.running, "allowed": s.allowed, "used": s.used, "kind": s.kind.map(kind), "amount": s.amount,
        "agreed": t.agreed, "role": doc["role"], "currency": doc["currency"], "digits": digits(text(doc, "currency")), "dem_at": when(s.dem_at), "forecast": when(s.forecast), "problem": s.problem, "show": doc["show"],
        "stays": running,
    })
}
