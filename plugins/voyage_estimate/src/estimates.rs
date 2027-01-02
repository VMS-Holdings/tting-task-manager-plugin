//! Estimates and the options in them.
use crate::ctx::Ctx;
use crate::edit::Sheet;
use crate::shape::{self, BODY, Reading};
use crate::store::{self, Doc, parse};
use crate::val::{DAY, list_mut, n, rows, text};
use crate::{brief, calc, legs, view};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

pub const KINDS: [&str; 3] = ["voyage", "relet", "tc"];
const MOST: usize = 20;

fn kind_of(a: &Value) -> Out<&'static str> {
    KINDS.into_iter().find(|k| a["kind"] == *k).or(a["kind"].is_null().then_some("voyage")).ok_or_else(|| user("bad.path"))
}

fn clip(s: &str, most: usize) -> String {
    s.trim().chars().take(most).collect()
}

pub fn list(x: &Ctx, a: &Value) -> Rpc {
    let since = a["days"].as_f64().map_or(0, |d| x.now - (d * DAY) as i64);
    let q = s(a, "q");
    let options = db::all(x.c, "SELECT o.estimate_id, o.id, o.name, o.kind, o.brief FROM options o JOIN estimates e ON e.id = o.estimate_id WHERE o.deleted_at IS NULL AND e.deleted_at IS NULL ORDER BY o.position, o.id", [], |r| {
        Ok((r.get::<_, i64>(0)?, json!({ "id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)? }), parse(r.get(4)?)))
    })?;
    let found = db::all(x.c, "SELECT id, name, sample, updated_at, main_id FROM estimates WHERE deleted_at IS NULL AND updated_at >= ?1 ORDER BY updated_at DESC, id DESC", [since], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, Option<i64>>(4)?))
    })?;
    let mut all = vec![];
    for (id, name, sample, at, main) in found {
        let own: Vec<_> = options.iter().filter(|(e, _, _)| *e == id).collect();
        let words = own.iter().map(|(_, o, b)| format!("{} {}", text(&o["name"]), text(&b["words"]))).collect::<Vec<_>>().join(" ");
        if !brief::fits(&q, &format!("{name} {words}")) {
            continue;
        }
        let briefs: Vec<Value> = own.iter().map(|(_, o, b)| brief::row(b, o.clone())).collect();
        let first = briefs.iter().find(|o| o["id"].as_i64() == main).or(briefs.first()).cloned().unwrap_or_default();
        all.push(json!({ "id": id, "name": name, "sample": sample, "updated_at": at, "main": first, "options": briefs }));
    }
    if let Some(key) = a["sort"].as_str() {
        brief::sort(&mut all, |r| if key == "name" { r["name"].clone() } else if key == "updated" { r["updated_at"].clone() } else { r["main"][key].clone() }, a["desc"] == true);
    }
    Ok(brief::page(all, a, 100))
}

pub fn insert(x: &Ctx, estimate: i64, name: &str, kind: &str, body: &Value) -> Out<i64> {
    let live = db::count(x.c, "SELECT count(*) FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL", [estimate])?;
    if live as usize >= MOST {
        return Err(user("error.too_many"));
    }
    let k = calc::calc(body, kind, None);
    x.c.execute(
        "INSERT INTO options (estimate_id, position, name, kind, body, brief, updated_at) VALUES (?1, (SELECT coalesce(max(position), 0) + 1 FROM options WHERE estimate_id = ?1), ?2, ?3, ?4, ?5, ?6)",
        params![estimate, clip(name, 40), kind, body.to_string(), brief::option(body, &k).to_string(), x.now],
    )?;
    Ok(x.c.last_insert_rowid())
}

/// The estimate changed: the sample is no longer as it came.
fn touch(x: &Ctx, id: i64) -> Out<()> {
    x.c.execute("UPDATE estimates SET updated_at = ?2, sample = CASE sample WHEN 0 THEN 0 ELSE 2 END WHERE id = ?1", params![id, x.now])?;
    Ok(db::bump(x.c)?)
}

pub fn make(x: &Ctx, name: &str, kind: &str, option: &str, body: &Value, sample: i64) -> Out<(i64, i64)> {
    x.c.execute("INSERT INTO estimates (name, sample, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)", params![clip(name, 80), sample, x.now])?;
    let id = x.c.last_insert_rowid();
    let option = insert(x, id, option, kind, body)?;
    x.c.execute("UPDATE estimates SET main_id = ?2 WHERE id = ?1", params![id, option])?;
    db::bump(x.c)?;
    Ok((id, option))
}

pub fn blank(x: &Ctx, kind: &str) -> Out<Value> {
    Ok(shape::blank_body(kind, text(&x.settings()?["currency"]), &x.t("sample.full", &[])))
}

/// A whole sheet out of the parts that are given.
pub fn body_of(x: &Ctx, kind: &str, given: &Value) -> Out<Value> {
    let mut b = blank(x, kind)?;
    for (k, v) in given.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        if !b[k].is_null() || k == "start" || k == "tc" {
            b[k] = v.clone();
        }
    }
    let mut b = shape::clean(BODY, &b, &mut Reading { tz: "", notes: vec![] })?;
    b["currency"] = json!(shape::currency(text(&b["currency"]))?);
    if rows(&b["legs"]).first().is_none_or(|l| l["type"] != "start") {
        list_mut(&mut b, "legs").insert(0, legs::new_leg("start"));
    }
    let places = crate::places::Places::load(x.c)?;
    let zones = store::rules(&b).zones;
    list_mut(&mut b, "legs").iter_mut().filter(|l| text(&l["tz"]).is_empty()).for_each(|l| legs::know_port(l, &places, zones));
    for c in list_mut(&mut b, "cargo") {
        if text(&c["unit"]).is_empty() {
            c["unit"] = json!("MT");
        }
        if kind == "relet" && c["out"].is_null() {
            c["out"] = shape::blank_terms();
        }
    }
    if let Some((key, _)) = crate::edit::faults(&b, kind).into_iter().next() {
        return Err(user(key));
    }
    Ok(b)
}

pub fn add(x: &Ctx, a: &Value) -> Rpc {
    let kind = kind_of(a)?;
    let name = Some(s(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| x.t("est.new_name", &[]));
    let body = body_of(x, kind, &a["body"])?;
    let (id, option) = make(x, &name, kind, &x.t("sample.option", &[("n", "1".into())]), &body, 0)?;
    Ok(json!({ "id": id, "option_id": option }))
}

/// Gives the estimate and its leading option.
fn both(x: &Ctx, id: i64) -> Rpc {
    let main = db::one(x.c, "SELECT coalesce((SELECT o.id FROM options o WHERE o.id = e.main_id AND o.deleted_at IS NULL), (SELECT o.id FROM options o WHERE o.estimate_id = e.id AND o.deleted_at IS NULL ORDER BY position LIMIT 1)) FROM estimates e WHERE e.id = ?1", [id], |r| r.get::<_, Option<i64>>(0))?;
    Ok(json!({ "id": id, "option_id": main.flatten() }))
}

fn named(x: &Ctx, id: i64) -> Out<String> {
    db::one(x.c, "SELECT name FROM estimates WHERE id = ?1 AND deleted_at IS NULL", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))
}

pub fn rename(x: &Ctx, a: &Value) -> Rpc {
    let id = n(&a["id"]) as i64;
    let now = named(x, id)?;
    let name = clip(&s(a, "name"), 80);
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    if a["old"].as_str().is_some_and(|old| old != now && name != now) {
        return Ok(json!({ "conflicts": [{ "path": "name", "now": now }] }));
    }
    x.c.execute("UPDATE estimates SET name = ?2 WHERE id = ?1", params![id, name])?;
    touch(x, id)?;
    both(x, id)
}

/// A copy is the person's own, also of the sample.
pub fn copy(x: &Ctx, a: &Value) -> Rpc {
    let id = n(&a["id"]) as i64;
    let was = named(x, id)?;
    let name = clip(&s(a, "name"), 80);
    let main = both(x, id)?["option_id"].as_i64();
    let all = db::all(x.c, "SELECT id, name, kind, body FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL ORDER BY position, id", [id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, parse(r.get(3)?)))
    })?;
    x.c.execute("INSERT INTO estimates (name, created_at, updated_at) VALUES (?1, ?2, ?2)", params![if name.is_empty() { was } else { name }, x.now])?;
    let to = x.c.last_insert_rowid();
    for (old, name, kind, body) in all {
        let option = insert(x, to, &name, &kind, &body)?;
        if Some(old) == main {
            x.c.execute("UPDATE estimates SET main_id = ?2 WHERE id = ?1", params![to, option])?;
        }
    }
    db::bump(x.c)?;
    both(x, to)
}

pub fn set_main(x: &Ctx, a: &Value) -> Rpc {
    let (id, option) = (n(&a["id"]) as i64, n(&a["option_id"]) as i64);
    if db::count(x.c, "SELECT count(*) FROM options WHERE id = ?1 AND estimate_id = ?2 AND deleted_at IS NULL", [option, id])? == 0 {
        return Err(user("error.gone"));
    }
    x.c.execute("UPDATE estimates SET main_id = ?2 WHERE id = ?1", [id, option])?;
    touch(x, id)?;
    both(x, id)
}

pub fn trash(x: &Ctx, id: i64, back: bool) -> Rpc {
    store::trash(x, "estimates", id, back)?;
    both(x, id)
}

/// Takes an estimate away for good, with its options.
pub fn erase(x: &Ctx, id: i64) -> Out<()> {
    x.c.execute("DELETE FROM edits WHERE doc IN (SELECT 'option:' || id FROM options WHERE estimate_id = ?1)", [id])?;
    for sql in ["DELETE FROM options WHERE estimate_id = ?1", "DELETE FROM estimates WHERE id = ?1"] {
        x.c.execute(sql, [id])?;
    }
    Ok(())
}

// ---------- options ----------

fn names(x: &Ctx, estimate: i64) -> Out<Vec<String>> {
    Ok(db::all(x.c, "SELECT name FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL", [estimate], |r| r.get(0))?)
}

fn new_name(x: &Ctx, estimate: i64) -> Out<String> {
    let used = names(x, estimate)?;
    let name = |n: usize| x.t("sample.option", &[("n", n.to_string())]);
    Ok((used.len() + 1..).map(name).find(|n| !used.contains(n)).unwrap_or_default())
}

fn like(x: &Ctx, estimate: i64, name: &str) -> Out<String> {
    let used = names(x, estimate)?;
    let short: String = name.chars().take(36).collect();
    Ok(if used.iter().any(|u| u == name) { (2..).map(|n| format!("{short} {n}")).find(|n| !used.contains(n)).unwrap_or_default() } else { name.into() })
}

fn show(x: &Ctx, id: i64) -> Rpc {
    view::get(x, &format!("option:{id}"))
}

pub fn option(x: &Ctx, id: &Value) -> Out<Doc> {
    store::open(x, &format!("option:{}", n(id)))
}

pub fn add_option(x: &Ctx, a: &Value) -> Rpc {
    let estimate = n(&a["estimate_id"]) as i64;
    named(x, estimate)?;
    let kind = kind_of(a)?;
    let id = insert(x, estimate, &new_name(x, estimate)?, kind, &body_of(x, kind, &a["body"])?)?;
    touch(x, estimate)?;
    show(x, id)
}

pub fn rename_option(x: &Ctx, a: &Value) -> Rpc {
    let d = option(x, &a["id"])?;
    let name = clip(&s(a, "name"), 40);
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    x.c.execute("UPDATE options SET name = ?2, updated_at = ?3 WHERE id = ?1", params![d.id, name, x.now])?;
    touch(x, d.parent)?;
    show(x, d.id)
}

pub fn copy_option(x: &Ctx, a: &Value) -> Rpc {
    let d = option(x, &a["id"])?;
    let id = insert(x, d.parent, &like(x, d.parent, &d.name)?, &d.kind, &d.body)?;
    let at = db::all(x.c, "SELECT id FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL ORDER BY position, id", [d.parent], |r| r.get::<_, i64>(0))?.iter().position(|o| *o == d.id).unwrap_or(0);
    place(x, d.parent, id, at + 1)?;
    touch(x, d.parent)?;
    show(x, id)
}

/// A voyage and a relet have the same cells, so one becomes the other. A time charter has others: it is made beside the option.
pub fn convert(x: &Ctx, a: &Value) -> Rpc {
    let mut d = option(x, &a["id"])?;
    let kind = kind_of(a)?;
    if kind == d.kind {
        return show(x, d.id);
    }
    if kind == "tc" || d.kind == "tc" {
        let mut b = blank(x, kind)?;
        for k in ["currency", "rates", "vessel", "set", "prices", "start", "hire", "hire_comm"] {
            b[k] = d.body[k].clone();
        }
        let id = insert(x, d.parent, &like(x, d.parent, &x.t(&format!("kind.{kind}"), &[]))?, kind, &b)?;
        touch(x, d.parent)?;
        return show(x, id);
    }
    store::convert(x, &mut d, kind, |_, b| {
        b["lock"] = Value::Null;
        // The terms given on stay with a voyage too, for the way back.
        list_mut(b, "cargo").iter_mut().filter(|c| kind == "relet" && c["out"].is_null()).for_each(|c| c["out"] = shape::blank_terms());
        Ok(())
    })?;
    show(x, d.id)
}

fn place(x: &Ctx, estimate: i64, id: i64, to: usize) -> Out<()> {
    let mut all = db::all(x.c, "SELECT id FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL ORDER BY position, id", [estimate], |r| r.get::<_, i64>(0))?;
    all.retain(|o| *o != id);
    all.insert(to.min(all.len()), id);
    for (i, o) in all.iter().enumerate() {
        x.c.execute("UPDATE options SET position = ?2 WHERE id = ?1", params![o, i as f64 + 1.0])?;
    }
    Ok(())
}

pub fn move_option(x: &Ctx, a: &Value) -> Rpc {
    let d = option(x, &a["id"])?;
    place(x, d.parent, d.id, n(&a["to"]).max(0.0) as usize)?;
    touch(x, d.parent)?;
    show(x, d.id)
}

/// Shows the option beside it. An estimate always has one, so a blank one takes the place of the last.
pub fn delete_option(x: &Ctx, a: &Value) -> Rpc {
    let d = option(x, &a["id"])?;
    let all = db::all(x.c, "SELECT id FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL ORDER BY position, id", [d.parent], |r| r.get::<_, i64>(0))?;
    let at = all.iter().position(|o| *o == d.id).unwrap_or(0);
    let next = match all.get(at + 1).or_else(|| at.checked_sub(1).and_then(|i| all.get(i))) {
        Some(id) => *id,
        None => insert(x, d.parent, &new_name(x, d.parent)?, &d.kind, &blank(x, &d.kind)?)?,
    };
    store::trash(x, "options", d.id, false)?;
    x.c.execute("UPDATE estimates SET main_id = ?2 WHERE id = ?1 AND main_id = ?3", [d.parent, next, d.id])?;
    touch(x, d.parent)?;
    let mut v = show(x, next)?;
    v["deleted"] = json!(d.id);
    Ok(v)
}

pub fn restore_option(x: &Ctx, id: i64) -> Rpc {
    let estimate = db::one(x.c, "SELECT o.estimate_id FROM options o JOIN estimates e ON e.id = o.estimate_id WHERE o.id = ?1 AND e.deleted_at IS NULL", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    if names(x, estimate)?.len() >= MOST {
        return Err(user("error.too_many"));
    }
    store::trash(x, "options", id, true)?;
    touch(x, estimate)?;
    show(x, id)
}

// ---------- the same values in all options ----------

fn put_all(sheet: &mut Sheet, b: &mut Value, v: &Value) -> Out<()> {
    let tc = sheet.kind == "tc";
    let money = |v: &Value| if v.is_number() { json!({ "v": v, "cur": null }) } else { v.clone() };
    if v["rate"].is_number() && !tc {
        b["lock"] = Value::Null;
    }
    for k in ["hire", "hire_comm"] {
        if let Some(new) = v.get(k) {
            sheet.set(b, k, new)?;
        }
    }
    for k in ["rate", "address", "broker"] {
        for c in v.get(k).filter(|_| !tc).map_or(vec![], |_| rows(&b["cargo"]).to_vec()) {
            sheet.set(b, &format!("cargo/{}/{k}", text(&c["id"])), &v[k])?;
        }
    }
    for (f, p) in v["prices"].as_object().into_iter().flatten() {
        sheet.set(b, &format!("prices/{f}"), p)?;
    }
    for (k, path) in [("comms", "comms/amount"), ("hold", "hold")] {
        if let Some(new) = v.get(k) {
            sheet.set(b, path, &money(new))?;
        }
    }
    for (port, new) in v["charge"].as_object().into_iter().flatten() {
        for l in rows(&b["legs"]).to_vec().iter().skip(1).filter(|l| text(&l["port"]).eq_ignore_ascii_case(port)) {
            let p = format!("legs/{}/charge", text(&l["id"]));
            sheet.set(b, &format!("{p}/mode"), &json!("one"))?;
            sheet.set(b, &format!("{p}/toll"), &Value::Null)?;
            sheet.set(b, &format!("{p}/one"), &money(new))?;
        }
    }
    Ok(())
}

pub fn set_all(x: &Ctx, a: &Value) -> Rpc {
    let estimate = n(&a["estimate_id"]) as i64;
    named(x, estimate)?;
    let ids = db::all(x.c, "SELECT id FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL ORDER BY position, id", [estimate], |r| r.get::<_, i64>(0))?;
    let batch = plugin_kit::unique();
    let mut out = vec![];
    for id in ids {
        let mut d = option(x, &json!(id))?;
        let before = d.calc(x.now).profit;
        let after = if a["dry"] == true {
            let ((), b, _) = store::worked(x, &d, |sheet, b| put_all(sheet, b, &a["values"]))?;
            calc::calc(&b, &d.kind, None).profit
        } else {
            store::edit(x, &mut d, Some(&batch), |sheet, b| put_all(sheet, b, &a["values"]))?;
            d.calc(x.now).profit
        };
        out.push(json!({ "id": id, "name": d.name, "before": before, "after": after }));
    }
    Ok(if a["dry"] == true { json!({ "rows": out }) } else { json!({ "rows": out, "batch": batch }) })
}
