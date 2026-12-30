//! Products, assemblies, parts and drawings: finding, making, editing, naming a version, going back.
use crate::app::{Cx, no};
use crate::effect;
use crate::history::{self, Mark, Tab, stale};
use crate::model::{self, Filter, Item, id, item, number_arg, qty, qty_text, rows};
use crate::{bom, docs};
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};

const MOST_NAME: usize = 120;
const MOST_EXT: usize = 25;

// ---------- the list ----------
fn filters(a: &Value) -> Filter {
    let mut f = Filter::default();
    f.find(&s(a, "q"), &["i.number", "i.ext", "i.name", "i.labels"]);
    if s(a, "kind") == "part" {
        f.only("i.category NOT IN ('product', 'assembly', 'doc')");
    } else {
        f.is("i.category", s(a, "kind"));
    }
    f.is("i.status", s(a, "status"));
    if model::on(a, "changed") {
        f.only("i.changed = 1");
    }
    f
}

fn order(a: &Value) -> String {
    let way = if model::on(a, "desc") { "DESC" } else { "ASC" };
    let by = match s(a, "sort").as_str() {
        "name" => format!("i.name COLLATE NOCASE {way}"),
        "rev" => format!("i.rev GLOB '[A-Z]*' {way}, length(i.rev) {way}, i.rev {way}"),
        "status" => format!("CASE i.status WHEN 'design' THEN 0 WHEN 'proto' THEN 1 WHEN 'prod' THEN 2 ELSE 3 END {way}"),
        "updated" => format!("i.updated {way}"),
        _ => format!("i.number {way}"),
    };
    format!("{by}, i.number")
}

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let f = filters(a);
    let total = db::count(cx.c, &format!("SELECT count(*) FROM items i WHERE {}", f.sql()), f.with())?;
    let (limit, offset) = model::page(a);
    let sql = format!("SELECT i.id, i.updated FROM items i WHERE {} ORDER BY {} LIMIT {limit} OFFSET {offset}", f.sql(), order(a));
    let found: Vec<(i64, i64)> = db::all(cx.c, &sql, f.with(), |r| Ok((r.get(0)?, r.get(1)?)))?;
    let next_lot = model::next_lot(cx)?;
    let one = |(id, updated): (i64, i64)| {
        let mut b = model::brief(cx, id)?;
        let when = effect::when_of(cx, id, next_lot)?;
        b["when"] = json!({ "kind": when["kind"], "rev": when["rev"], "next": when["next"] });
        b["updated"] = json!(updated);
        Ok(b)
    };
    Ok(json!({ "total": total, "rows": found.into_iter().map(one).collect::<Out<Vec<_>>>()? }))
}

// ---------- one item ----------
/// Why something cannot be done, as a key without `error.` and its words.
fn why(f: Fault) -> Value {
    let (key, vars) = f.1.split_once('|').unwrap_or((&f.1, "{}"));
    json!({ "key": key.trim_start_matches("error."), "vars": model::parsed(vars) })
}

fn reason(done: Out<()>) -> Value {
    done.map_or_else(why, |()| Value::Null)
}

fn may_delete(cx: &Cx, i: &Item) -> Out<()> {
    if i.rel.is_some() || i.status != "design" {
        return Err(no("released", json!({})));
    }
    if let Some((_, number)) = model::open_change(cx, i.id)? {
        return Err(no("in_change", json!({ "number": number })));
    }
    let holding = model::ids(cx, "SELECT DISTINCT parent FROM bom WHERE child = ?1 ORDER BY parent", &[i.id.into()])?;
    if holding.is_empty() { Ok(()) } else { Err(no("in_bom", json!({ "names": model::names(cx, &holding)? }))) }
}

fn can(cx: &Cx, i: &Item) -> Out<Value> {
    let free = model::free(cx, i.id).map(|_| ());
    let open = free.is_ok();
    let first = open && i.status == "design" && i.rel.is_none();
    let lot = if i.kind() == "doc" { Err(user("error.lot_doc")) } else { i.rel.map(|_| ()).ok_or(user("error.no_release")) };
    Ok(json!({ "delete": reason(may_delete(cx, i)), "category": first, "revert": open && i.changed && i.rel.is_some(), "label": first,
        "edit": reason(free), "lot": reason(lot) }))
}

fn counts(cx: &Cx, i: &Item) -> Out<Value> {
    let n = |sql: &str| db::count(cx.c, sql, [i.id]);
    Ok(json!({
        "bom": n("SELECT count(*) FROM bom WHERE parent = ?1")?,
        "lots": n("SELECT count(*) FROM lots l WHERE item = ?1 OR EXISTS (SELECT 1 FROM lot_rows r WHERE r.lot = l.id AND r.item = ?1)")?,
        "suppliers": n("SELECT count(DISTINCT d.supplier) FROM delivery_lines l JOIN deliveries d ON d.id = l.delivery WHERE l.item = ?1 AND EXISTS (SELECT 1 FROM sends x WHERE x.delivery = d.id)")?,
    }))
}

pub fn get(cx: &Cx, a: &Value) -> Rpc {
    let i = item(cx, id(a, "id")?)?;
    let hist = a["hist"].as_i64();
    let then = history::snap_at(cx, i.id, hist)?;
    let n = counts(cx, &i)?;
    let docs = docs::rows_of(cx, i.id, &then, hist.is_none())?;
    let mut out = model::brief(cx, i.id)?;
    let more = json!({ "v": i.v, "descr": i.descr, "weight": i.weight.map(qty_text), "labels": i.labels, "created": i.created, "updated": i.updated,
        "when": effect::when_of(cx, i.id, model::next_lot(cx)?)?, "bom_count": n["bom"], "doc_count": docs.len(), "lot_count": n["lots"],
        "supplier_count": n["suppliers"], "docs": docs, "can": can(cx, &i)?, "old": null,
        "draft": if out["lock"]["state"] == "draft" { out["lock"].clone() } else { Value::Null },
        "src": i.src.as_ref().map(|(plugin, id)| json!({ "plugin": plugin, "id": id })) });
    out.as_object_mut().into_iter().for_each(|o| o.extend(more.as_object().cloned().unwrap_or_default()));
    if let Some(hist) = hist {
        for k in ["number", "name", "ext", "descr", "category", "unit", "status", "rev", "labels", "photo"] {
            out[k] = then[k].clone();
        }
        let sql = "SELECT at, changed FROM history WHERE id = ?1";
        let (at, changed): (i64, bool) = db::one(cx.c, sql, [hist], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default();
        let no = json!({ "key": "old_version", "vars": {} });
        out["weight"] = json!(then["weight"].as_i64().map(qty_text));
        out["bom_count"] = json!(rows(&then, "bom").len());
        out["file"] = then["file"].clone();
        out["changed"] = json!(changed);
        out["can"] = json!({ "delete": no, "category": false, "revert": false, "label": false, "edit": no, "lot": no });
        out["old"] = json!({ "hist": hist, "rev": then["rev"], "status": then["status"], "at": at });
    }
    Ok(out)
}

// ---------- making and editing ----------
pub fn name_of(a: &Value) -> Out<String> {
    let name = s(a, "name");
    match name.chars().count() {
        0 => Err(user("error.name")),
        n if n > MOST_NAME => Err(user("error.name_long")),
        _ => Ok(name),
    }
}

fn ext_owner(cx: &Cx, ext: &str, me: Option<i64>) -> Out<Option<String>> {
    let ext = ext.trim();
    if ext.is_empty() {
        return Ok(None);
    }
    // SQLite lowers only ASCII, so other letters are compared here.
    let near = if ext.is_ascii() { "AND lower(trim(ext)) = lower(?2)" } else { "AND ?2 = ?2" };
    let sql = format!("SELECT number || ' ' || name, ext FROM items WHERE trim(ext) <> '' AND id IS NOT ?1 {near}");
    let all: Vec<(String, String)> = db::all(cx.c, &sql, (me, ext), |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(all.into_iter().find(|x| x.1.trim().to_lowercase() == ext.to_lowercase()).map(|x| x.0))
}

/// Whether an outside number can be used: short enough, and no other item has it.
pub fn ext_free(cx: &Cx, ext: &str, me: Option<i64>) -> Out<bool> {
    Ok(ext.chars().count() <= MOST_EXT && ext_owner(cx, ext, me)?.is_none())
}

pub fn ext_of(cx: &Cx, a: &Value, me: Option<i64>) -> Out<String> {
    let ext = s(a, "ext");
    if ext.chars().count() > MOST_EXT {
        return Err(user("error.ext_long"));
    }
    ext_owner(cx, &ext, me)?.map_or(Ok(ext.clone()), |name| Err(no("ext_used", json!({ "ext": ext, "name": name }))))
}

fn weight_of(cx: &Cx, a: &Value) -> Out<Option<i64>> {
    let text = number_arg(&a["weight"], &cx.env.lang);
    if text.is_empty() { Ok(None) } else { qty(&text).map(Some).ok_or(user("error.weight")) }
}

/// Makes an item from its fields and gives its id. The number is the next one of its category.
pub fn create(cx: &Cx, a: &Value) -> Out<i64> {
    let (name, ext, weight) = (name_of(a)?, ext_of(cx, a, None)?, weight_of(cx, a)?);
    let category = Some(s(a, "category")).filter(|c| !c.is_empty()).unwrap_or_else(|| "other".into());
    let unit = Some(s(a, "unit")).filter(|u| model::UNITS.contains(&u.as_str())).unwrap_or_else(|| "ea".into());
    let number = model::item_number(cx, &category)?;
    let src = |k: &str| a["from"][k].as_str().map(String::from).or_else(|| a["from"][k].as_i64().map(|n| n.to_string()));
    cx.c.execute(
        "INSERT INTO items (number, category, name, ext, descr, unit, weight, labels, src_plugin, src_id, sample, by, created, updated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        plugin_kit::rusqlite::params![
            number,
            category,
            name,
            ext,
            s(a, "descr"),
            unit,
            weight,
            json!(model::labels(&a["labels"])).to_string(),
            src("plugin"),
            src("id"),
            cx.sample,
            cx.by,
            cx.at
        ],
    )?;
    let item = cx.c.last_insert_rowid();
    history::mark(cx, item, None, Mark { kind: "new", log: Some("item_new"), ..Mark::default() })?;
    Ok(item)
}

/// Writes the fields that were given. One that was not stays as it is.
fn write_fields(cx: &Cx, i: &Item, a: &Value) -> Out<()> {
    let given = |k: &str| a.get(k).is_some();
    let name = if given("name") { name_of(a)? } else { i.name.clone() };
    let ext = if given("ext") { ext_of(cx, a, Some(i.id))? } else { i.ext.clone() };
    let descr = if given("descr") { s(a, "descr") } else { i.descr.clone() };
    let unit = Some(s(a, "unit")).filter(|u| model::UNITS.contains(&u.as_str())).unwrap_or_else(|| i.unit.clone());
    let weight = if given("weight") { weight_of(cx, a)? } else { i.weight };
    let labels = if given("labels") { json!(model::labels(&a["labels"])) } else { i.labels.clone() };
    cx.c.execute(
        "UPDATE items SET name = ?2, ext = ?3, descr = ?4, unit = ?5, weight = ?6, labels = ?7 WHERE id = ?1",
        (i.id, name, ext, descr, unit, weight, labels.to_string()),
    )?;
    Ok(())
}

pub fn save(cx: &Cx, a: &Value) -> Rpc {
    let list = a["bom"].as_array();
    let Some(me) = a["id"].as_i64() else {
        let me = create(cx, a)?;
        if let Some(list) = list.filter(|l| !l.is_empty()) {
            let i = item(cx, me)?;
            history::edit(cx, me, Mark { log: None, ..Mark::default() }, || bom::replace(cx, &i, list))?;
        }
        let i = item(cx, me)?;
        return Ok(json!({ "id": me, "v": i.v, "number": i.number }));
    };
    if let Some(conflict) = stale(cx, Tab::Items, me, a)? {
        return Ok(conflict);
    }
    let i = model::free(cx, me)?;
    let v = history::edit(cx, me, Mark::default(), || {
        write_fields(cx, &i, a)?;
        // A part has no BOM, and the screen may still send an empty one.
        list.filter(|l| !l.is_empty() || model::has_bom(&i.category)).map_or(Ok(()), |l| bom::replace(cx, &i, l))
    })?;
    Ok(json!({ "id": me, "v": v, "number": i.number }))
}

pub fn copy(cx: &Cx, a: &Value) -> Rpc {
    let i = item(cx, id(a, "id")?)?;
    let suffix = a["suffix"].as_str().unwrap_or_default().trim_end();
    let room = MOST_NAME.saturating_sub(suffix.chars().count());
    let name = i.name.chars().take(room).collect::<String>() + suffix;
    let fields = json!({ "name": name, "category": i.category, "descr": i.descr, "unit": i.unit, "weight": i.weight.map(qty_text), "labels": i.labels });
    let me = create(cx, &fields)?;
    history::edit(cx, me, Mark { log: None, ..Mark::default() }, || {
        cx.c.execute("UPDATE items SET photo = ?2, draws = ?3, draws_rev = ?4 WHERE id = ?1", (me, &i.photo, i.draws, &i.draws_rev))?;
        cx.c.execute(
            "INSERT INTO bom (parent, child, qty, seq, refs, note, pin, pos) SELECT ?1, child, qty, seq, refs, note, pin, pos FROM bom WHERE parent = ?2 ORDER BY pos, id",
            (me, i.id),
        )?;
        cx.c.execute("INSERT INTO links (item, doc, pin, pos) SELECT ?1, doc, pin, pos FROM links WHERE item = ?2 ORDER BY pos, id", (me, i.id))?;
        docs::copy_file(cx, &i, me)
    })?;
    Ok(json!({ "id": me, "number": item(cx, me)?.number }))
}

pub fn delete(cx: &Cx, a: &Value) -> Rpc {
    let i = item(cx, id(a, "id")?)?;
    may_delete(cx, &i)?;
    cx.c.execute("DELETE FROM bom WHERE parent = ?1", [i.id])?;
    cx.c.execute("DELETE FROM items WHERE id = ?1", [i.id])?;
    Ok(json!({}))
}

/// An item that was never released and may be edited now, or the answer that it changed meanwhile.
fn first_design(cx: &Cx, a: &Value) -> Out<Result<Item, Value>> {
    let me = id(a, "id")?;
    if let Some(conflict) = stale(cx, Tab::Items, me, a)? {
        return Ok(Err(conflict));
    }
    let i = model::free(cx, me)?;
    if i.rel.is_some() {
        return Err(user("error.released"));
    }
    if i.status == "design" { Ok(Ok(i)) } else { Err(user("error.not_design")) }
}

/// Whether what an item already holds fits another category.
fn fits(cx: &Cx, i: &Item, category: &str) -> Out<bool> {
    let any = |sql: &str| Ok(db::count(cx.c, sql, [i.id])? > 0) as Out<bool>;
    let doc = |c: &str| c == "doc";
    if doc(category) != doc(&i.category) {
        let sql = "SELECT (SELECT count(*) FROM bom WHERE child = ?1 OR parent = ?1) + (SELECT count(*) FROM links WHERE doc = ?1 OR item = ?1) + (SELECT count(*) FROM files WHERE doc = ?1)";
        return Ok(!any(sql)?);
    }
    Ok(model::has_bom(category) || !any("SELECT count(*) FROM bom WHERE parent = ?1")?)
}

pub fn category(cx: &Cx, a: &Value) -> Rpc {
    let i = match first_design(cx, a)? {
        Ok(i) => i,
        Err(conflict) => return Ok(conflict),
    };
    let to = s(a, "category");
    if to == i.category {
        return Ok(json!({ "id": i.id, "v": i.v, "number": i.number }));
    }
    if !fits(cx, &i, &to)? {
        return Err(user("error.category_kept"));
    }
    let number = model::item_number(cx, &to)?;
    let v = history::edit(cx, i.id, Mark::default(), || {
        cx.c.execute("UPDATE items SET category = ?2, number = ?3 WHERE id = ?1", (i.id, &to, &number))?;
        Ok(())
    })?;
    Ok(json!({ "id": i.id, "v": v, "number": number }))
}

/// Saves a design under a version name. It is not a release.
pub fn label(cx: &Cx, a: &Value) -> Rpc {
    let i = match first_design(cx, a)? {
        Ok(i) => i,
        Err(conflict) => return Ok(conflict),
    };
    let rev = model::rev_typed(&s(a, "rev"));
    if !model::rev_fits("design", &rev) {
        return Err(no("rev_bad", json!({ "rev": rev })));
    }
    let memo: String = s(a, "memo").chars().take(500).collect();
    let v = history::edit(cx, i.id, Mark { kind: "label", memo: &memo, ..Mark::default() }, || {
        cx.c.execute("UPDATE items SET rev = ?2 WHERE id = ?1", (i.id, &rev))?;
        Ok(())
    })?;
    Ok(json!({ "id": i.id, "v": v }))
}

pub fn photo(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    if let Some(conflict) = stale(cx, Tab::Items, me, a)? {
        return Ok(conflict);
    }
    model::free(cx, me)?;
    let sha = if a["upload"].is_null() { None } else { Some(docs::store_picture(cx, &a["upload"])?) };
    let v = history::edit(cx, me, Mark::default(), || {
        cx.c.execute("UPDATE items SET photo = ?2 WHERE id = ?1", (me, sha))?;
        Ok(())
    })?;
    Ok(json!({ "id": me, "v": v }))
}

// ---------- back to the last release ----------
/// The last release and what of it is no longer there.
fn last_release(cx: &Cx, i: &Item) -> Out<(Value, Vec<String>)> {
    let snap = history::release_snap(cx, i.rel.ok_or(user("error.no_release"))?)?;
    let mut lost = vec![];
    for r in rows(&snap, "bom").iter().chain(rows(&snap, "docs")) {
        if item(cx, r["item"].as_i64().unwrap_or(0)).is_err() {
            lost.push(format!("{} {}", s(r, "number"), s(r, "name")));
        }
    }
    let ext = s(&snap, "ext");
    if !ext.is_empty() && !ext_free(cx, &ext, Some(i.id))? {
        lost.push(format!("{} {ext}", cx.t("field.ext", &[])));
    }
    Ok((snap, lost))
}

pub fn revert_look(cx: &Cx, a: &Value) -> Rpc {
    let i = item(cx, id(a, "id")?)?;
    let (snap, lost) = last_release(cx, &i)?;
    Ok(json!({ "diffs": history::diff(&history::snap(cx, i.id)?, &snap), "lost": lost }))
}

fn put_back(cx: &Cx, i: &Item, snap: &Value) -> Out<()> {
    let ext = Some(s(snap, "ext")).filter(|e| ext_free(cx, e, Some(i.id)).unwrap_or(false)).unwrap_or_default();
    let draws = snap["draws"]["id"].as_i64().filter(|d| item(cx, *d).is_ok());
    cx.c.execute(
        "UPDATE items SET name = ?2, ext = ?3, descr = ?4, unit = ?5, weight = ?6, labels = ?7, photo = ?8, draws = ?9, draws_rev = ?10, file = ?11 WHERE id = ?1",
        plugin_kit::rusqlite::params![
            i.id,
            s(snap, "name"),
            ext,
            s(snap, "descr"),
            s(snap, "unit"),
            snap["weight"].as_i64(),
            snap["labels"].to_string(),
            snap["photo"].as_str(),
            draws,
            snap["draws_rev"].as_str(),
            snap["file"]["n"].as_i64()
        ],
    )?;
    let there = |r: &&Value| item(cx, r["item"].as_i64().unwrap_or(0)).is_ok();
    let list: Vec<Value> = rows(snap, "bom").iter().filter(there).map(|r| {
        let mut r = r.clone();
        r["qty"] = json!(r["qty"].as_i64().map(qty_text));
        r
    }).collect();
    if model::has_bom(&i.category) {
        bom::replace(cx, i, &list)?;
    }
    cx.c.execute("DELETE FROM links WHERE item = ?1", [i.id])?;
    for (pos, r) in rows(snap, "docs").iter().filter(there).enumerate() {
        cx.c.execute("INSERT INTO links (item, doc, pin, pos) VALUES (?1, ?2, ?3, ?4)", (i.id, r["item"].as_i64(), r["pin"].as_i64(), pos as i64))?;
    }
    Ok(())
}

pub fn revert(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    if let Some(conflict) = stale(cx, Tab::Items, me, a)? {
        return Ok(conflict);
    }
    let i = model::free(cx, me)?;
    let (snap, _) = last_release(cx, &i)?;
    if !i.changed {
        return Err(user("error.nothing"));
    }
    let v = history::edit(cx, me, Mark { kind: "revert", ..Mark::default() }, || put_back(cx, &i, &snap))?;
    Ok(json!({ "id": me, "v": v }))
}
