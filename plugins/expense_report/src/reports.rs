//! Reports of expenses and their way from draft to approval and back.
use crate::app::{Act, Log};
use crate::expenses::{clip, conflict, long};
use crate::limits::{self, Calc, Violation};
use crate::model::{self, Data, Expense, Report};
use crate::rpc::{Out, Rpc, user};
use crate::state::{self, View};
use crate::{db, receipts, review, setup};
use serde_json::{Value, json};

const TITLE_MAX: usize = 100;
const NAME_MAX: usize = 40;
const REASON_MAX: usize = 500;
const COMMENT_MAX: usize = 1000;

fn auto_title(a: &Act<'_>, d: &Data, r: &Report) -> String {
    let inside = d.of_report(r.id);
    let (Some(from), Some(to)) = (inside.iter().map(|e| &e.date).min(), inside.iter().map(|e| &e.date).max()) else {
        return a.env.t("default.new_report", &[]);
    };
    let filled = [("{submitter}", r.submitter.as_str()), ("{from}", from), ("{to}", to), ("{month}", &from[..7])].iter().fold(d.title_form.clone(), |t, (k, v)| t.replace(k, v));
    let title = clip(&filled, TITLE_MAX);
    if title.is_empty() { a.env.t("default.new_report", &[]) } else { title }
}

/// Lets the title follow what is in the report, until a person writes their own.
pub fn retitle(a: &Act<'_>, id: i64) -> Out<()> {
    let d = a.data()?;
    let Some(r) = d.report(id).filter(|r| r.title_auto && r.state == "draft") else { return Ok(()) };
    let title = auto_title(a, &d, r);
    if title != r.title {
        a.c.execute("UPDATE reports SET title = ?2, updated_at = ?3 WHERE id = ?1", (id, title, a.now))?;
    }
    Ok(())
}

pub fn retitle_all(a: &Act<'_>) -> Out<()> {
    for r in a.data()?.reports.iter().filter(|r| r.title_auto && r.state == "draft") {
        retitle(a, r.id)?;
    }
    Ok(())
}

pub fn create(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let given = args["title"].as_str().map(str::trim).filter(|t| !t.is_empty());
    if given.is_some_and(|t| long(t, TITLE_MAX)) {
        return Err(user("error.too_long"));
    }
    let me = d.person(d.me()).map(|p| p.name.clone()).unwrap_or_default();
    let name = |k: &str| args[k].as_str().map(|n| clip(n, NAME_MAX));
    let mut r = Report {
        title: given.map_or_else(|| a.env.t("default.new_report", &[]), String::from),
        title_auto: given.is_none(),
        state: "draft".into(),
        submitter: name("submitter").filter(|n| !n.is_empty()).unwrap_or(me),
        approver: name("approver").unwrap_or_default(),
        ..Report::default()
    };
    r.put(a.c, a.now, &[])?;
    a.log(Log { report: Some(r.id), what: "created", ..Log::default() })?;
    let ids = model::ids(args, "expenses");
    let done = if ids.is_empty() { json!({ "skipped": 0 }) } else { put(a, &json!({ "id": r.id, "ids": ids }))? };
    Ok(json!({ "id": r.id, "skipped": done["skipped"] }))
}

fn in_state<'a>(d: &'a Data, id: &Value, state: &str) -> Out<&'a Report> {
    let r = d.need_report(id)?;
    if r.state == state { Ok(r) } else { Err(user(format!("error.not_{state}"))) }
}

pub fn put(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let r = in_state(&d, &args["id"], "draft")?;
    let ids = model::ids(args, "ids");
    if ids.is_empty() {
        return Err(user("error.nothing"));
    }
    if r.returned_on.is_some() && d.is_policy("block_new_after_return") {
        return Err(user("error.put_after_return"));
    }
    let mut sort = d.of_report(r.id).iter().map(|e| e.report_sort).max().unwrap_or(0);
    let mut n = 0;
    for old in ids.iter().filter_map(|id| d.expense(*id)).filter(|e| d.state(e) == "loose") {
        sort += 1;
        let mut e = old.clone();
        e.report = Some(r.id);
        e.report_sort = sort;
        e.put(a.c, a.now, &["report"])?;
        a.log(Log { report: Some(r.id), expense: Some(e.id), what: "put", shop: &e.shop, ..Log::default() })?;
        n += 1;
    }
    retitle(a, r.id)?;
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

/// Takes expenses out of the drafts they are in. Gives how many.
pub fn take_out(a: &Act<'_>, d: &Data, ids: &[i64]) -> Out<usize> {
    let mut from = vec![];
    for old in ids.iter().filter_map(|id| d.expense(*id)).filter(|e| d.state(e) == "draft") {
        let mut e = old.clone();
        from.extend(e.report.take());
        e.put(a.c, a.now, &["report"])?;
        a.log(Log { report: old.report, expense: Some(e.id), what: "taken", shop: &e.shop, ..Log::default() })?;
    }
    let n = from.len();
    from.sort_unstable();
    from.dedup();
    for r in from {
        retitle(a, r)?;
    }
    Ok(n)
}

pub fn take(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let r = in_state(&d, &args["id"], "draft")?;
    let ids = model::ids(args, "ids");
    let mine: Vec<i64> = ids.iter().copied().filter(|id| d.expense(*id).is_some_and(|e| e.report == Some(r.id))).collect();
    let n = take_out(a, &d, &mine)?;
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

/// The extra fields: as they are now while it is a draft, as they were when it was handed in after that.
fn fields(a: &Act<'_>, r: &Report) -> Out<Vec<Value>> {
    if r.state != "draft" {
        return Ok(r.fields.as_array().cloned().unwrap_or_default());
    }
    let value_of = |id: &Value| r.fields.as_array().into_iter().flatten().find(|f| f["id"] == *id).and_then(|f| f["value"].as_str()).map(String::from);
    let mut out = setup::fields(a.c)?;
    for f in &mut out {
        f["value"] = json!(value_of(&f["id"]).unwrap_or_else(|| f["initial"].as_str().unwrap_or_default().into()));
    }
    Ok(out)
}

pub fn get(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let r = v.d.need_report(&args["id"])?;
    let history = db::all(a.c, "SELECT at, who, what, field, before, after, shop FROM history WHERE report = ?1 ORDER BY id DESC LIMIT 1000", [r.id], |r| {
        Ok(json!({ "at": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?, "field": r.get::<_, String>(3)?,
            "before": r.get::<_, String>(4)?, "after": r.get::<_, String>(5)?, "shop": r.get::<_, String>(6)? }))
    })?;
    let comments = db::all(a.c, "SELECT id, who, at, text FROM comments WHERE report = ?1 ORDER BY id DESC", [r.id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)?, "text": r.get::<_, String>(3)? }))
    })?;
    Ok(json!({ "report": v.report(r, &state::report_files(a.c)?, &state::comment_counts(a.c)?), "fields": fields(a, r)?, "history": history, "comments": comments,
        "review": review::view(a, &v, &args["id"], true)? }))
}

pub fn save(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let Some(old) = args["id"].as_i64().and_then(|id| d.report(id)) else { return Ok(conflict("purged", Value::Null, vec![])) };
    let rev = args["rev"].as_i64();
    if old.state == "approved" && rev == Some(old.rev) {
        return Err(user("error.approved"));
    }
    if rev != Some(old.rev) && (args["force"] != true || old.state == "approved") {
        let gone = if old.state == "approved" { "approved" } else { "" };
        let mut now = v.report(old, &state::report_files(a.c)?, &state::comment_counts(a.c)?);
        now["fields"] = json!(fields(a, old)?);
        return Ok(conflict(gone, now, model::changed_since(a.c, "report", old.id, rev.unwrap_or(0))?));
    }
    if old.state != "draft" {
        return Err(user("error.not_draft"));
    }
    let mut r = old.clone();
    let mut changed: Vec<&str> = vec![];
    if let Some(title) = args["title"].as_str().map(str::trim) {
        if title.is_empty() {
            return Err(user("error.need_title"));
        }
        if long(title, TITLE_MAX) {
            return Err(user("error.too_long"));
        }
        if title != r.title {
            r.title = title.into();
            r.title_auto = false;
            changed.push("title");
        }
    }
    for (key, at) in [("submitter", &mut r.submitter), ("approver", &mut r.approver)] {
        if let Some(name) = args[key].as_str().map(|n| clip(n, NAME_MAX)).filter(|n| n != at) {
            *at = name;
            changed.push(key);
        }
    }
    let mut kept = fields(a, old)?;
    if let Some(given) = args["fields"].as_object() {
        for f in &mut kept {
            let Some(value) = given.get(&f["id"].to_string()).and_then(Value::as_str) else { continue };
            if long(value, 2000) {
                return Err(user("error.too_long"));
            }
            check_value(f, value)?;
            if f["value"] != value {
                a.log(Log { report: Some(r.id), what: "edited", field: f["label"].as_str().unwrap_or_default(), before: f["value"].as_str().unwrap_or_default(), after: value, ..Log::default() })?;
                f["value"] = json!(value);
                if !changed.contains(&"fields") {
                    changed.push("fields");
                }
            }
        }
        r.fields = json!(kept.iter().map(|f| json!({ "id": f["id"], "value": f["value"] })).collect::<Vec<_>>());
    }
    if changed.is_empty() {
        return Ok(json!({ "id": r.id }));
    }
    for (key, before, after) in [("title", &old.title, &r.title), ("submitter", &old.submitter, &r.submitter), ("approver", &old.approver, &r.approver)] {
        if before != after {
            a.log(Log { report: Some(r.id), what: "edited", field: key, before, after, ..Log::default() })?;
        }
    }
    r.put(a.c, a.now, &changed)?;
    retitle(a, r.id)?;
    Ok(json!({ "id": r.id }))
}

fn check_value(f: &Value, value: &str) -> Out<()> {
    let ok = value.is_empty()
        || match f["kind"].as_str() {
            Some("date") => crate::dates::parse(value).is_some(),
            Some("choice") => f["options"].as_array().is_some_and(|o| o.iter().any(|o| o == value)),
            _ => true,
        };
    if ok { Ok(()) } else { Err(user(if f["kind"] == "date" { "error.bad_date" } else { "error.need_options" })) }
}

pub fn delete(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let ids = model::ids(args, "ids");
    let mut n = 0;
    for r in ids.iter().filter_map(|id| d.report(*id)).filter(|r| r.state == "draft") {
        remove(a, &d, r)?;
        n += 1;
    }
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

/// Deletes a report in any state; what was in it is on its own again.
pub fn remove(a: &Act<'_>, d: &Data, r: &Report) -> Out<()> {
    for old in d.of_report(r.id) {
        let e = Expense { report: None, held: Value::Null, frozen: Value::Null, exported_on: None, ..old.clone() };
        e.clone().put(a.c, a.now, &["report"])?;
    }
    let files = db::all(a.c, "SELECT file FROM report_files WHERE report = ?1", [r.id], |r| r.get(0))?;
    a.c.execute("DELETE FROM reports WHERE id = ?1", [r.id])?;
    receipts::drop_unused(a, &files)?;
    model::forget_changes(a.c, "report", r.id)
}

/// Expenses put in after the report was last given back.
fn new_after_return(a: &Act<'_>, d: &Data, r: &Report) -> Out<Vec<i64>> {
    if r.returned_on.is_none() {
        return Ok(vec![]);
    }
    let last = db::count(a.c, "SELECT COALESCE(MAX(id), 0) FROM history WHERE report = ?1 AND what = 'returned'", [r.id])?;
    let mut out = vec![];
    for e in d.of_report(r.id) {
        let late = db::count(a.c, "SELECT COUNT(*) FROM history WHERE report = ?1 AND expense = ?2 AND what = 'put' AND id > ?3", (r.id, e.id, last))?;
        if late > 0 && e.returned_on.is_none() {
            out.push(e.id);
        }
    }
    Ok(out)
}

fn is_expired(d: &Data, e: &Expense) -> bool {
    let (rule, from) = match &e.returned_on {
        Some(day) => ("expiry_returned", day),
        None => ("expiry", &e.date),
    };
    let p = &d.policy[rule];
    d.is_policy(rule) && p["days"].as_i64().is_some_and(|n| limits::days_between(from, &d.today, p["weekdays"] == true) > n)
}

pub fn blocks(a: &Act<'_>, v: &View, r: &Report) -> Out<Vec<Value>> {
    let d = &v.d;
    let inside = d.of_report(r.id);
    let mut out = vec![];
    if inside.is_empty() {
        out.push(json!({ "kind": "empty", "ids": [], "label": "" }));
    }
    let mut see = |kind: &str, on: bool, ids: Vec<i64>| {
        if on && !ids.is_empty() {
            out.push(json!({ "kind": kind, "ids": ids, "label": "" }));
        }
    };
    let pick = |f: &dyn Fn(&Expense) -> bool| inside.iter().filter(|e| f(e)).map(|e| e.id).collect::<Vec<i64>>();
    see("no_category", d.is_policy("block_no_category"), pick(&|e| e.category.is_none()));
    see("violation", d.is_policy("block_violation"), pick(&|e| v.calcs.get(&e.id).is_some_and(|c| !c.violations.is_empty())));
    see("expired", true, pick(&|e| is_expired(d, e)));
    see("new_after_return", d.is_policy("block_new_after_return"), new_after_return(a, d, r)?);
    for f in fields(a, r)? {
        if f["required"] == true && f["value"].as_str().is_none_or(|t| t.trim().is_empty()) {
            out.push(json!({ "kind": "field", "ids": [], "label": f["label"] }));
        }
    }
    Ok(out)
}

/// Each kind of broken rule once, with the expenses that break it.
pub fn grouped(v: &View, inside: &[&Expense]) -> Vec<Value> {
    let mut out: Vec<(Violation, Vec<i64>)> = vec![];
    for e in inside {
        for found in v.calcs.get(&e.id).into_iter().flat_map(|c| &c.violations) {
            let key = Violation { others: vec![], person: found.person.filter(|_| found.kind == "guest_year"), ..found.clone() };
            match out.iter_mut().find(|(k, _)| *k == key) {
                Some((_, ids)) => ids.push(e.id),
                None => out.push((key, vec![e.id])),
            }
        }
    }
    out.into_iter()
        .map(|(k, ids)| {
            let mut one = k.json();
            one["ids"] = json!(ids);
            one
        })
        .collect()
}

pub fn check(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let r = v.d.need_report(&args["id"])?;
    Ok(json!({ "blocks": blocks(a, &v, r)?, "violations": grouped(&v, &v.d.of_report(r.id)) }))
}

pub fn submit(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let old = in_state(&v.d, &args["id"], "draft")?;
    let blocks = blocks(a, &v, old)?;
    let is = |kind: &str| blocks.iter().any(|b| b["kind"] == kind);
    if !blocks.is_empty() {
        let only_fields = blocks.iter().all(|b| b["kind"] == "field");
        return Err(user(if is("empty") { "error.empty_report" } else if only_fields { "error.need_field" } else { "error.blocked" }));
    }
    let id = old.id;
    hand_in(a, &v.d, id)?;
    Ok(json!({ "id": id }))
}

/// Hands a draft in, whatever the rules say.
pub fn hand_in(a: &Act<'_>, d: &Data, id: i64) -> Out<()> {
    let old = d.need_report(&json!(id))?;
    let mut r = old.clone();
    r.fields = json!(fields(a, old)?);
    r.state = "review".into();
    r.submitted_at = Some(a.now);
    if r.returned_on.is_some() && r.submitted_on.is_some() {
        r.resubmitted_on = Some(a.today.clone());
    } else {
        r.submitted_on = Some(a.today.clone());
    }
    r.put(a.c, a.now, &["state"])?;
    for old in d.of_report(r.id) {
        let mut e = old.clone();
        e.held = d.hold(e.category);
        e.put(a.c, a.now, &["state"])?;
    }
    a.log(Log { report: Some(r.id), what: "submitted", ..Log::default() })
}

/// A report that is a draft again: what was written down when it was handed in no longer counts.
fn back_to_draft(a: &Act<'_>, d: &Data, r: &mut Report, returned: Option<&str>) -> Out<()> {
    r.state = "draft".into();
    r.submitted_at = None;
    for old in d.of_report(r.id) {
        let mut e = old.clone();
        e.held = Value::Null;
        if let Some(reason) = returned {
            e.returned_on = Some(a.today.clone());
            e.return_reason = reason.into();
        }
        e.put(a.c, a.now, &["state"])?;
    }
    Ok(())
}

pub fn recall(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let mut r = in_state(&d, &args["id"], "review")?.clone();
    back_to_draft(a, &d, &mut r, None)?;
    if r.resubmitted_on.take().is_none() {
        r.submitted_on = None;
    }
    r.put(a.c, a.now, &["state"])?;
    a.log(Log { report: Some(r.id), what: "recalled", ..Log::default() })?;
    retitle(a, r.id)?;
    Ok(json!({ "id": r.id }))
}

/// What an approved expense keeps, whatever the rules become later.
fn frozen(d: &Data, e: &Expense, calc: &Calc) -> Value {
    let mut out = calc.json();
    let booked = limits::booked(d, e, calc);
    out["pay"] = json!(booked.map(|b| b.0));
    out["vat"] = json!(booked.map(|b| b.1));
    out
}

pub fn approve(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let ids = model::ids(args, "ids");
    let mut n = 0;
    for old in ids.iter().filter_map(|id| v.d.report(*id)).filter(|r| r.state == "review") {
        let mut r = old.clone();
        r.state = "approved".into();
        r.approved_on = Some(a.today.clone());
        r.put(a.c, a.now, &["state"])?;
        for old in v.d.of_report(r.id) {
            let mut e = old.clone();
            e.frozen = frozen(&v.d, &e, &v.calc(e.id));
            e.put(a.c, a.now, &["state"])?;
        }
        a.log(Log { report: Some(r.id), what: "approved", ..Log::default() })?;
        n += 1;
    }
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

pub fn reopen(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let mut r = in_state(&d, &args["id"], "approved")?.clone();
    r.state = "review".into();
    r.approved_on = None;
    r.exported_on = None;
    r.put(a.c, a.now, &["state"])?;
    for old in d.of_report(r.id) {
        let mut e = old.clone();
        e.frozen = Value::Null;
        e.exported_on = None;
        e.put(a.c, a.now, &["state"])?;
    }
    a.log(Log { report: Some(r.id), what: "reopened", ..Log::default() })?;
    Ok(json!({ "id": r.id }))
}

pub fn give_back(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let old = in_state(&d, &args["id"], "review")?;
    let reason = args["reason"].as_str().unwrap_or_default().trim();
    if reason.is_empty() {
        return Err(user("error.need_reason"));
    }
    if long(reason, REASON_MAX) {
        return Err(user("error.too_long"));
    }
    let inside = d.of_report(old.id);
    let picked: Vec<&Expense> = match args["ids"].is_null() {
        true => inside.clone(),
        false => {
            let ids = model::ids(args, "ids");
            inside.iter().copied().filter(|e| ids.contains(&e.id)).collect()
        }
    };
    if picked.is_empty() && !inside.is_empty() {
        return Err(user("error.nothing"));
    }
    if picked.len() == inside.len() {
        let mut r = old.clone();
        r.returned_on = Some(a.today.clone());
        r.return_reason = reason.into();
        back_to_draft(a, &d, &mut r, Some(reason))?;
        r.put(a.c, a.now, &["state"])?;
        a.log(Log { report: Some(r.id), what: "returned", after: reason, ..Log::default() })?;
        return Ok(json!({ "id": r.id, "moved": null }));
    }
    let mut to = Report {
        id: 0,
        title: clip(&a.env.t("default.returned_title", &[("title", old.title.clone())]), TITLE_MAX),
        title_auto: false,
        state: "draft".into(),
        returned_on: Some(a.today.clone()),
        return_reason: reason.into(),
        submitted_at: None,
        resubmitted_on: None,
        exported_on: None,
        ..old.clone()
    };
    to.put(a.c, a.now, &[])?;
    a.log(Log { report: Some(to.id), what: "created", ..Log::default() })?;
    a.log(Log { report: Some(to.id), what: "returned", after: reason, ..Log::default() })?;
    for old in picked {
        let mut e = old.clone();
        e.report = Some(to.id);
        e.held = Value::Null;
        e.returned_on = Some(a.today.clone());
        e.return_reason = reason.into();
        e.put(a.c, a.now, &["report", "state"])?;
        a.log(Log { report: e.report, expense: Some(e.id), what: "put", shop: &e.shop, ..Log::default() })?;
        a.log(Log { report: old.report, expense: Some(e.id), what: "returned_part", after: reason, shop: &e.shop, ..Log::default() })?;
    }
    let mut r = old.clone();
    r.put(a.c, a.now, &["expenses"])?;
    Ok(json!({ "id": r.id, "moved": to.id }))
}

pub fn comment(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let r = d.need_report(&args["id"])?;
    let text = args["text"].as_str().unwrap_or_default().trim();
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if long(text, COMMENT_MAX) {
        return Err(user("error.too_long"));
    }
    a.c.execute("INSERT INTO comments (report, who, at, text) VALUES (?1, ?2, ?3, ?4)", (r.id, a.who, a.now, text))?;
    Ok(json!({ "id": a.c.last_insert_rowid() }))
}

