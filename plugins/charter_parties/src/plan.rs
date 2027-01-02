//! Many charters at once: the liftings of a contract of affreightment, or copies of a voyage. First a table to look over, then the work.
use crate::cargo::{share, starts};
use crate::clock::{self, DAY};
use crate::doc::{Bad, NAME, Ty, clean, field, text, whole};
use crate::num::{Frac, frac};
use crate::save::By;
use crate::store::{self, New, Rec};
use crate::{copy, tasks, view};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{db, now_ms};

const MOST: i64 = 200;
const WEEK_MS: i64 = 7 * 86_400_000;

fn source(c: &Connection, args: &Value) -> Out<Rec> {
    let r = store::alive(c, args["id"].as_i64().unwrap_or(0))?;
    let want = if s(args, "what") == "liftings" { "coa" } else { "voyage" };
    if r.kind != want || r.template.is_some() { Err(user("error.failed")) } else { Ok(r) }
}

fn last_seq(lifts: &[Rec]) -> i64 {
    lifts.iter().filter_map(|l| l.seq).max().unwrap_or(0)
}

/// The template the liftings are made from: the one asked for, or the one the contract names.
fn template(c: &Connection, args: &Value, r: &Rec) -> Out<Option<Rec>> {
    let id = args["template"].as_i64().or_else(|| r.doc["template"].as_i64());
    let found = id.map_or(Ok(None), |id| store::get(c, id))?.filter(|t| t.template.is_some() && t.kind == "voyage");
    if args["template"].is_i64() && found.is_none() { Err(user("error.template_gone")) } else { Ok(found) }
}

/// Reads one number of the request, or what stands in the contract.
fn number(args: &Value, key: &str, or: Option<Frac>, (min, max): (i64, i64), bad: &mut Vec<Bad>) -> Option<Frac> {
    let v = clean(&Ty::Num { min, max, places: 4 }, &args[key], key, bad);
    frac(&v).or(or)
}

pub fn look(c: &Connection, args: &Value) -> Rpc {
    let r = source(c, args)?;
    let coa = r.kind == "coa";
    let mut bad = vec![];
    let settings = store::settings(c)?;
    let lifts = if coa { store::liftings(c, r.id)? } else { vec![] };
    let place = template(c, args, &r)?.filter(|t| !crate::cargo::port(&t.doc, "load").is_empty()).map_or_else(|| r.doc.clone(), |t| t.doc);
    let (first, last) = (clock::date(&r.doc["start"]), clock::date(&r.doc["end"]));
    let promised = ["firm", "optional"].iter().filter_map(|k| frac(&r.doc[*k])).fold(Frac::ZERO, |a, b| a + b);
    let n = number(args, "n", (coa && !promised.is_zero()).then_some(promised), (1, MOST), &mut bad).map_or(0, |n| n.floor() as i64);
    let days = number(args, "days", first.zip(last).map(|(a, b)| Frac::int((b - a).num_days().max(0).into())), (0, 3650), &mut bad).unwrap_or(Frac::ZERO);
    let start = clean(&Ty::Stamp, &args["start"], "start", &mut bad);
    let start = clock::at(&start).or_else(|| first.map(clock::start_of)).or_else(|| crate::cargo::laycan(&r.doc).0);
    let length = number(args, "laycan_days", settings["laycan_days"].as_i64().map(|n| Frac::int(n.into())), (1, 365), &mut bad).map_or(10, |n| n.floor() as i64);
    let qty = frac(&clean(field("coa", "qty").unwrap_or(&Ty::Date), &args["qty"], "qty", &mut bad)).or_else(|| frac(&r.doc["qty"]));
    if n < 1 && bad.is_empty() {
        bad.push(Bad::new("n", "range"));
    }
    if start.is_none() && !bad.iter().any(|b| b.at == "start") {
        bad.push(Bad::new("start", "date"));
    }
    let (Some(start), true) = (start, bad.is_empty()) else { return Ok(json!({ "bad": bad.iter().map(Bad::json).collect::<Vec<_>>(), "rows": null, "v": r.v })) };

    let shares = match qty {
        Some(q) if coa => share(q, n).into_iter().map(Some).collect(),
        q => vec![q; n as usize],
    };
    let status = s(args, "status");
    let status = if view::VOYAGE.contains(&status.as_str()) { status } else { "enquiry".into() };
    let firm = frac(&r.doc["firm"]).map_or(i64::MAX, |f| f.floor() as i64);
    let before = last_seq(&lifts);
    let rows: Vec<Value> = starts(start, days, n)
        .into_iter()
        .zip(shares)
        .enumerate()
        .map(|(k, (from, q))| {
            json!({ "key": format!("p{}", k + 1), "qty": q.map(|q| q.text(3)), "from": clock::show(from), "to": clock::show(from + length * DAY - 1), "load": crate::cargo::port(&place, "load"),
                "dis": crate::cargo::port(&place, "dis"), "status": status, "firm": !coa || before + (k as i64) < firm, "vessel": "" })
        })
        .collect();
    let mut warn = vec![];
    if coa && !promised.is_zero() && Frac::int((before + n).into()) > promised {
        warn.push("why.more_liftings");
    }
    if rows.first().is_some_and(|r| r["load"] == "" || r["dis"] == "") {
        warn.push("why.no_ports");
    }
    Ok(sums(&json!({ "v": r.v, "rows": rows, "warn": warn, "tol_pct": args.get("tol_pct").unwrap_or(&r.doc["tol_pct"]), "tol": args["tol"].as_str().unwrap_or(text(&r.doc, "tol")) }), if coa { qty } else { None }))
}

/// Adds the sum of the rows, and what is missing of the whole quantity.
fn sums(answer: &Value, total: Option<Frac>) -> Value {
    let sum = answer["rows"].as_array().into_iter().flatten().filter_map(|r| frac(&r["qty"])).fold(Frac::ZERO, |a, b| a + b);
    let mut out = answer.clone();
    out["qty"] = json!(sum.text(3));
    out["diff"] = json!(total.map(|t| t - sum).filter(|d| !d.is_zero()).map(|d| d.text(3)));
    out
}

struct Line {
    qty: Value,
    from: Value,
    to: Value,
    load: String,
    dis: String,
    status: String,
    firm: bool,
    vessel: String,
}

fn line(r: &Value, n: usize, bad: &mut Vec<Bad>) -> Line {
    let key = r["key"].as_str().map_or_else(|| format!("p{}", n + 1), String::from);
    let mut pick = |name: &str, ty: Ty| clean(&ty, &r[name], &format!("rows/{key}/{name}"), bad);
    let word = |v: Value| v.as_str().unwrap_or_default().to_string();
    let out = Line {
        qty: pick("qty", Ty::Num { min: 0, max: 999_999_999_999, places: 3 }),
        from: pick("from", Ty::Stamp),
        to: pick("to", Ty::StampEnd),
        load: word(pick("load", Ty::Text(NAME))),
        dis: word(pick("dis", Ty::Text(NAME))),
        status: word(pick("status", Ty::One(&["enquiry", "opportunity", "target", "offer", "confirmed", "fixed", "scheduled"]))),
        firm: r["firm"] != false,
        vessel: word(pick("vessel", Ty::Text(NAME))),
    };
    if clock::at(&out.from).zip(clock::at(&out.to)).is_some_and(|(a, b)| b < a) {
        bad.push(Bad::new(format!("rows/{key}/to"), "order"));
    }
    out
}

/// Puts a port first of its way, with the terms it has among those that can be chosen.
fn set_port(doc: &mut Value, way: &str, port: &str) {
    if port.is_empty() || crate::cargo::port(doc, way) == port {
        return;
    }
    let same = |r: &Value| r["way"] == *way && text(r, "port").trim().to_lowercase() == port.trim().to_lowercase();
    let known = crate::doc::rows(doc, "options").iter().chain(crate::doc::rows(doc, "ports")).find(|r| same(r)).cloned();
    let Some(all) = doc["ports"].as_array_mut() else { return };
    let mut row = known.unwrap_or_else(|| json!({ "way": way, "berth": "", "cargo": "", "qty": null, "rate": null, "terms": "", "turn": null }));
    row["port"] = json!(port);
    match all.iter_mut().find(|r| r["way"] == *way) {
        Some(first) => {
            row["id"] = first["id"].clone();
            *first = row;
        }
        None => {
            row["id"] = json!(format!("{way}1"));
            all.push(row);
        }
    }
}

pub fn make(c: &Connection, args: &Value, by: &By) -> Rpc {
    let once: String = s(args, "once").chars().take(80).collect();
    if once.is_empty() {
        return Err(user("error.failed"));
    }
    if let Some(answer) = db::one(c, "SELECT answer FROM once WHERE key = ?1", [&once], |r| r.get::<_, String>(0))? {
        let mut out: Value = from_str(&answer).unwrap_or_default();
        out["view"] = view::of(c, out["of"].as_i64().unwrap_or(0))?;
        return Ok(out);
    }
    let r = source(c, args)?;
    if args["v"].as_i64() != Some(r.v) {
        return Ok(json!({ "stale": true, "v": r.v }));
    }
    let given = args["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
    if given.is_empty() || given.len() as i64 > MOST {
        return Err(user("error.limit_rows"));
    }
    let mut bad = vec![];
    let lines: Vec<Line> = given.iter().enumerate().map(|(n, x)| line(x, n, &mut bad)).collect();
    let own: Vec<(&str, Value)> = [("tol_pct", Ty::Num { min: 0, max: 100, places: 4 }), ("tol", Ty::One(crate::doc::TOLS))]
        .into_iter()
        .filter(|(key, _)| args.get(*key).is_some())
        .map(|(key, ty)| (key, clean(&ty, &args[key], key, &mut bad)))
        .collect();
    if !bad.is_empty() {
        return Ok(json!({ "bad": bad.iter().map(Bad::json).collect::<Vec<_>>(), "view": null }));
    }
    let coa = r.kind == "coa";
    let mut base = if coa { from_coa(&r, template(c, args, &r)?) } else { copy::terms(&r, r.coa.map_or(Ok(None), |id| store::get(c, id))?.as_ref().map(|x| &x.doc)) };
    for (key, v) in own {
        base[key] = v;
    }
    let mut seq = if coa { last_seq(&store::liftings(c, r.id)?) } else { 0 };
    let mut ids = vec![];
    for l in lines {
        seq += 1;
        let mut doc = base.clone();
        doc["qty"] = l.qty;
        doc["laycan"] = json!({ "from": l.from, "to": l.to, "firm": false, "narrow_from": null, "narrow_to": null });
        doc["vessel"] = json!(l.vessel);
        set_port(&mut doc, "load", &l.load);
        set_port(&mut doc, "dis", &l.dis);
        let no = if coa { store::lifting_number(c, &r.no, seq)? } else { store::next_number(c, "voyage", &r.side, "")? };
        let id = store::insert(c, &New { kind: "voyage", side: &r.side, no: &no, status: &l.status, template: None, coa: coa.then_some((r.id, seq)), firm: l.firm, sample: r.sample, doc: &doc })?;
        by.note(c, id, "status", "", &by.status(&l.status))?;
        if coa {
            tasks::nominate(c, &r.doc, &store::need(c, id)?)?;
        }
        ids.push(id);
    }
    if coa {
        by.note(c, r.id, "liftings", "", &ids.len().to_string())?;
    }
    // The next table is made from what there is now.
    store::update(c, &r)?;
    let answer = json!({ "n": ids.len(), "ids": ids, "of": r.id });
    c.execute("DELETE FROM once WHERE at < ?1", [now_ms() - WEEK_MS])?;
    c.execute("INSERT INTO once (key, answer, at) VALUES (?1, ?2, ?3)", params![once, answer.to_string(), now_ms()])?;
    let mut out = answer;
    out["view"] = view::of(c, r.id)?;
    Ok(out)
}

/// The terms of a lifting: those of the contract, with the ports and conditions of the template over them.
fn from_coa(r: &Rec, template: Option<Rec>) -> Value {
    let mut doc = r.doc.clone();
    doc["use_coa"] = json!(true);
    doc["freight"] = json!([]);
    for key in ["source", "note", "handover", "voyage"] {
        doc[key] = json!("");
    }
    if let Some(t) = template {
        for (key, v) in t.doc.as_object().into_iter().flatten() {
            let blank = v.is_null() || *v == "" || v.as_array().is_some_and(Vec::is_empty);
            if !blank && !matches!(key.as_str(), "party" | "currency" | "cargo" | "unit" | "qty" | "use_coa" | "laycan") {
                doc[key] = v.clone();
            }
        }
        if t.doc["freight"].as_array().is_some_and(|f| !f.is_empty()) {
            doc["use_coa"] = json!(false);
        }
    }
    whole("voyage", &doc, &mut vec![])
}
