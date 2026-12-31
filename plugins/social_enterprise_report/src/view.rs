//! What the screen shows of the reports. The tools give parts of the same.
use crate::calc::{Calc, staff_out, weak};
use crate::catalog::{self, FIELDS, SECTIONS};
use crate::checks::{self, Check};
use crate::day;
use crate::sample;
use crate::store::{self, Book, Line, Report};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};

pub const PAGE: usize = 100;

pub fn status(r: &Report, blank: usize) -> &'static str {
    match r {
        r if r.approved => "approved",
        r if r.fixed.is_some() => "fixed",
        r if r.fix_asked.is_some() => "fix_asked",
        r if r.submitted.is_some() => "submitted",
        r if r.done && blank == 0 => "done",
        _ => "writing",
    }
}
/// Days until the report is due, from the real today, also for the sample.
fn days(year: i32) -> i64 {
    (day::due(year) - day::today()).num_days()
}
pub fn head(b: &Book, checks: &[Check]) -> Value {
    let r = &b.report;
    let (blank, fix, look) = checks::counts(checks);
    let late = r.fixed.as_ref().zip(r.fix_due.as_ref()).is_some_and(|(f, d)| f > d);
    json!({ "id": r.id, "year": r.year, "sample": r.sample, "touched": r.touched, "name": b.s("company.name"), "status": status(r, blank), "due": day::write(day::due(r.year)),
        "days": if r.submitted.is_none() { json!(days(r.year)) } else { Value::Null }, "submitted": r.submitted, "fix_asked": r.fix_asked, "fix_due": r.fix_due, "fixed": r.fixed,
        "late": late, "approved": r.approved, "done": r.done, "at": r.at, "blank": blank, "fix": fix, "look": look })
}

/// The report a person works on now: not handed in, due soonest. Else the newest. The sample only when there is nothing else.
pub fn current(c: &Connection) -> Out<Option<Report>> {
    let all = store::reports(c)?;
    let own = || all.iter().filter(|r| !r.sample);
    let open = own().filter(|r| r.submitted.is_none()).min_by_key(|r| { let d = days(r.year); (d < 0, d.abs()) });
    Ok(open.or_else(|| own().next()).or_else(|| all.first()).cloned())
}

pub fn state(c: &Connection, env: &Env) -> Out<Value> {
    let mut rows = vec![];
    for r in store::reports(c)? {
        let b = store::book(c, r.id)?;
        rows.push(head(&b, &checks::run(c, &b)?));
    }
    let suggested = day::suggested_year(day::today());
    // The names of the official form, for people who read the screen in another language.
    let sections = SECTIONS.map(|s| format!("sections.{s}"));
    let names = sections.iter().map(|k| (k.clone(), json!(env.texts.t("ko", k, &[]))));
    let ko: Map<String, Value> = if env.lang == "ko" { Map::new() } else { FIELDS.iter().filter(|f| !f.ko.is_empty()).map(|f| (f.key.to_string(), json!(f.ko))).chain(names).collect() };
    Ok(json!({ "rev": db::rev(c)?, "today": day::write(day::today()), "suggested": suggested, "next": { "year": suggested, "due": day::write(day::due(suggested)), "days": days(suggested) },
        "current": current(c)?.map(|r| r.id), "reports": rows, "ko": ko }))
}

/// For the widgets: the report of now and what to look at first in it.
pub fn glance(c: &Connection) -> Out<Value> {
    let suggested = day::suggested_year(day::today());
    let next = json!({ "year": suggested, "due": day::write(day::due(suggested)), "days": days(suggested) });
    let Some(r) = current(c)? else { return Ok(json!({ "report": null, "checks": [], "next": next })) };
    let b = store::book(c, r.id)?;
    let checks = checks::run(c, &b)?;
    let mut open: Vec<&Check> = checks.iter().filter(|k| !k.passed).collect();
    open.sort_by_key(|k| match k.level { checks::Level::Fix => 0, checks::Level::Blank => 1, checks::Level::Look => 2 });
    Ok(json!({ "report": head(&b, &checks), "checks": open.iter().take(12).map(|k| k.json()).collect::<Vec<_>>(), "next": next }))
}

/// Everything of one report but the staff list.
pub fn report(c: &Connection, id: i64) -> Out<Value> {
    let b = store::book(c, id)?;
    let checks = checks::run(c, &b)?;
    let fields: Map<String, Value> =
        b.fields.iter().map(|(k, f)| (k.clone(), json!({ "v": f.value, "origin": f.origin, "material": f.material, "quote": f.quote, "note": f.note }))).collect();
    let mut lines = Map::new();
    for kind in catalog::KINDS.iter().filter(|k| **k != "staff") {
        lines.insert(kind.to_string(), json!(b.of(kind).map(Line::json).collect::<Vec<_>>()));
    }
    for a in lines["article"].as_array_mut().into_iter().flatten() {
        let changed = a["data"]["changed"].as_str().and_then(day::parse);
        a["due"] = json!(changed.map(|d| day::write(day::articles_due(d))));
        a["counted"] = json!(changed.is_some_and(|d| day::in_year(d, b.year())));
    }
    let last = store::before(c, b.year())?.filter(|r| r.id != id);
    // The profit of the year before is in the report of that year.
    let suggest = match &last {
        Some(l) if l.year == b.year() - 1 => {
            let was = store::book(c, l.id)?;
            json!({ "prev_net": Calc::new(&was).net(), "prev_reserve": was.n("profit.reserve") })
        }
        _ => json!({}),
    };
    let materials = db::all(
        c,
        "SELECT m.id, m.name, m.type, m.at, (SELECT count(*) FROM lines l WHERE l.material = m.id) + (SELECT count(*) FROM fields f WHERE f.material = m.id) FROM materials m WHERE m.report = ?1 ORDER BY m.id DESC",
        [id],
        |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "type": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "used": r.get::<_, i64>(4)? })),
    )?;
    let files: Vec<Value> = checks::files(c, id)?.iter().map(|f| json!({ "id": f.id, "doc": f.doc, "name": f.name, "size": f.size })).collect();
    let uses: Map<String, Value> = SECTIONS.iter().map(|s| (s.to_string(), json!(checks::use_of(&b, s)))).collect();
    Ok(json!({
        "rev": db::rev(c)?, "head": head(&b, &checks), "fields": fields, "lines": lines, "calc": Calc::new(&b).json(), "checks": checks.iter().map(Check::json).collect::<Vec<_>>(),
        "states": checks::states(&b, &checks), "uses": uses, "docs": checks::docs(&b), "files": files, "materials": materials, "staff": b.of("staff").count(),
        "last": last.map(|l| json!({ "id": l.id, "year": l.year })), "suggest": suggest,
        "sample_minutes": if b.report.sample { json!(sample::minutes(b.year())) } else { Value::Null },
    }))
}

/// Columns that must be filled in for everybody who is counted.
pub const STAFF_MUST: [&str; 9] = ["birth", "gender", "group", "job", "hours", "wage", "form", "social_job", "other_support"];

/// `filter`: all, counted, out or blank. `no` is the place in the whole list.
pub fn staff(b: &Book, q: &str, filter: &str, from: usize, most: usize) -> Value {
    let q = q.trim().to_lowercase();
    let mut rows = vec![];
    let mut total = 0;
    for (i, l) in b.of("staff").enumerate() {
        let out = staff_out(l, b.year());
        let blank = out == Some("no_joined") || (out.is_none() && STAFF_MUST.iter().any(|k| l.data[k].is_null()));
        let on = match filter { "counted" => out.is_none(), "out" => out.is_some(), "blank" => blank, _ => true };
        if !on || !(q.is_empty() || l.s("name").to_lowercase().contains(&q)) {
            continue;
        }
        total += 1;
        if total > from && rows.len() < most {
            let mut v = l.json();
            v["no"] = json!(i + 1);
            v["out"] = json!(out);
            v["weak"] = json!(weak(l, b.year()));
            v["blank"] = json!(blank);
            rows.push(v);
        }
    }
    json!({ "rows": rows, "total": total, "all": b.of("staff").count() })
}
