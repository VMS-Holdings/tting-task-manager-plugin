//! Making a record and changing its values.
use super::rows::{self, Named, Row, address_key, by_ids, live, rec};
use super::text::filled;
use super::work::{Table::ActivityLinks, Table::Records, bind, fresh_id};
use super::{How, Res, Work, act_change, addresses, bad, check, id_of, ids_of, int, links, moves, object, query, settings, stop, value_text};
use crate::cx::iso;
use crate::fields::{self, Edit, KINDS, Type};
use plugin_kit::db;
use plugin_kit::rpc::{Out, s};
use plugin_kit::rusqlite::params_from_iter;
use plugin_kit::serde_json::{Map, Value, json};

/// Activities this many days old go onto a new deal too.
const RECENT: i64 = 30 * 86_400_000;

fn once<T: PartialEq>(all: impl Iterator<Item = T>) -> Vec<T> {
    all.fold(vec![], |mut out, x| {
        if !out.contains(&x) {
            out.push(x);
        }
        out
    })
}

/// `cols` are columns of `records` besides the id and the batch.
pub fn insert(w: &Work, cols: &Map<String, Value>) -> Out<i64> {
    let id = fresh_id(w.c, "records")?;
    let names: String = cols.keys().map(|k| format!(", {k}")).collect();
    let marks: String = (3..cols.len() + 3).map(|n| format!(", ?{n}")).collect();
    let values = [json!(id), json!(w.batch)];
    w.c.prepare_cached(&format!("INSERT INTO records (id, batch{names}) VALUES (?1, ?2{marks})"))?
        .execute(params_from_iter(values.iter().chain(cols.values()).map(bind)))?;
    w.made((Records, id, 0));
    Ok(id)
}

/// Writes one column and its history. Nothing happens when the value is the same.
pub fn put(w: &Work, id: i64, key: &str, old: &Value, new: &Value, how: How) -> Out<()> {
    if old == new {
        return Ok(());
    }
    w.touch((Records, id, 0))?;
    w.c.prepare_cached(&format!("UPDATE records SET {key} = ?2 WHERE id = ?1"))?.execute((id, bind(new)))?;
    w.history(id, key, old, new, how)
}

/// Every value ready to be stored, or all that is wrong.
fn checked(w: &Work, kind: &str, set: &Map<String, Value>) -> Res<Map<String, Value>> {
    let (mut out, mut wrong) = (Map::new(), vec![]);
    for (key, value) in set {
        match check::field(w.cx, w.c, kind, key, value) {
            Ok(v) => {
                out.insert(key.clone(), v);
            }
            Err(e) => wrong.push(json!({ "field": key, "error": e })),
        }
    }
    if wrong.is_empty() { Ok(out) } else { stop(json!({ "bad": wrong })) }
}

fn is_named(kind: &str, v: &Map<String, Value>, addresses: bool) -> Res<()> {
    let has = |k: &str| v.get(k).is_some_and(|v| !v.is_null());
    match kind {
        "contact" if !has("first") && !has("last") && !has("email") && !addresses => bad("first", "bad.name_or_email"),
        "company" | "deal" if !has("name") => bad("name", "bad.empty"),
        _ => Ok(()),
    }
}

pub fn add(w: &Work, a: &Value) -> Res<Value> {
    let Some(kind) = KINDS.into_iter().find(|k| a["kind"] == *k) else { return bad("kind", "bad.choice") };
    let given = object(&a["v"]);
    let mut v = checked(w, kind, &given)?;
    let more = more_addresses(kind, a)?;
    is_named(kind, &v, !more.is_empty())?;
    let ties = tied_rows(w, a)?;
    if !given.contains_key("owner") {
        v.insert("owner".into(), settings::me(w.c)?);
    }
    if let Some(name) = v.get("owner").and_then(Value::as_str) {
        settings::remember(w, name)?;
    }
    if kind == "company" {
        domain_of_website(w, &mut v)?;
    }
    if kind == "deal" {
        prepare_deal(w, a, &given, &mut v, &ties)?;
    }
    let main = address_key(kind).and_then(|k| v.remove(k)).and_then(|m| m.as_str().map(String::from));
    let addresses = once(main.into_iter().chain(more));
    for value in &addresses {
        if let Some(dup) = addresses::taken(w, value, None)? {
            return stop(json!({ "dup": dup }));
        }
    }
    v.insert("kind".into(), json!(kind));
    v.insert("created_at".into(), json!(w.cx.now));
    let id = insert(w, &v)?;
    for (i, value) in addresses.iter().enumerate() {
        addresses::insert(w, id, value, i == 0)?;
    }
    if let Some(stage) = v.get("stage").and_then(int) {
        moves::enter(w, id, stage, w.cx.now)?;
    }
    act_change::auto_line(w, id, &json!({ "what": "created", "from": null, "to": null, "name": null }))?;
    tie_new(w, a, (id, kind), &ties)?;
    if let Some(from) = a["source"]["plugin"].as_str() {
        let row = a["source"]["row"].as_str().map(String::from).or_else(|| int(&a["source"]["row"]).map(|n| n.to_string())).unwrap_or_default();
        w.c.execute("INSERT OR IGNORE INTO sources (record, plugin, row_id) VALUES (?1, ?2, ?3)", (id, from, row))?;
    }
    Ok(json!({ "id": id, "batch": w.batch }))
}

fn more_addresses(kind: &str, a: &Value) -> Res<Vec<String>> {
    let Some(key) = address_key(kind) else { return Ok(vec![]) };
    let read = |v: &Value| {
        let v = v.as_str().unwrap_or_default();
        if kind == "contact" { check::email(v) } else { check::domain(v) }
    };
    a["emails"].as_array().into_iter().flatten().map(|v| read(v).or_else(|e| bad(key, e))).collect()
}

fn tied_rows(w: &Work, a: &Value) -> Res<Vec<Row>> {
    all_live(w, &once(ids_of(&a["links"]).into_iter().chain(int(&a["main"]))))
}

/// A page of a shop or a blog site is not the domain of the company, so that one only fills in when nobody has it.
fn domain_of_website(w: &Work, v: &mut Map<String, Value>) -> Res<()> {
    let has = |k: &str| v.get(k).and_then(Value::as_str);
    let (None, Some(site)) = (has("domain"), has("website")) else { return Ok(()) };
    let Ok(domain) = check::domain(site) else { return Ok(()) };
    let page = site.split_once("://").and_then(|(_, rest)| rest.split_once('/')).is_some_and(|(_, path)| !path.is_empty());
    if !page || addresses::taken(w, &domain, None)?.is_none() {
        v.insert("domain".into(), json!(domain));
    }
    Ok(())
}

fn prepare_deal(w: &Work, a: &Value, given: &Map<String, Value>, v: &mut Map<String, Value>, ties: &[Row]) -> Res<()> {
    let all = super::stages(w.c)?;
    let stage = match int(v.get("stage").unwrap_or(&Value::Null)) {
        Some(id) => all.iter().find(|s| s.id == id),
        None => all.first(),
    };
    let Some(stage) = stage else { return bad("stage", "bad.stage") };
    v.insert("stage".into(), json!(stage.id));
    if !stage.is_open() && v.get("close").is_none_or(Value::is_null) {
        v.insert("close".into(), json!(iso(w.cx.today())));
    } else if !given.contains_key("close") {
        v.insert("close".into(), json!(settings::default_close(w.cx, w.c)?));
    }
    let first = |kind: &str| ties.iter().find(|r| r.kind == kind).map(|r| Named { id: r.id, kind: r.kind.into(), name: r.name.clone() });
    let new_company = filled(&s(a, "new_company")).map(|name| Named { id: 0, kind: "company".into(), name });
    let draft = Row {
        id: 0,
        kind: "deal",
        name: String::new(),
        v: v.clone(),
        pos: 0.0,
        created_at: 0,
        deleted_at: None,
        sample: false,
        addresses: vec![],
        company: first("company").or(new_company),
        contact: first("contact"),
        calc: Default::default(),
    };
    let missing = moves::missing(&draft, stage);
    if !missing.is_empty() && a["incomplete"] != true {
        return stop(json!({ "missing": missing, "stage": stage.id }));
    }
    v.insert("pos".into(), json!(moves::places(w, stage.id, a.get("before"), &[0])?[0]));
    Ok(())
}

fn tie_new(w: &Work, a: &Value, new: (i64, &str), ties: &[Row]) -> Res<()> {
    for r in ties {
        links::tie(w, new, (r.id, r.kind))?;
    }
    if let Some(name) = filled(&s(a, "new_company")).filter(|_| new.1 != "company") {
        links::tie(w, new, (company_named(w, &name)?, "company"))?;
    }
    if let Some(company) = int(&a["main"]) {
        links::make_main(w, &live(w.cx, w.c, new.0)?, company)?;
    }
    match new.1 {
        "contact" => links::by_domain(w, new.0)?,
        "deal" => {
            if a["recent"] == true {
                bring_recent(w, new.0, ties)?;
            }
            links::advance(w, new.0)?;
        }
        _ => {}
    }
    for deal in ties.iter().filter(|r| r.kind == "deal") {
        links::advance(w, deal.id)?;
    }
    Ok(())
}

/// The one company of that name, else a new one.
fn company_named(w: &Work, name: &str) -> Res<i64> {
    let same: Vec<i64> =
        db::all(w.c, "SELECT id FROM records WHERE kind = 'company' AND name = ?1 AND deleted_at IS NULL AND sample = 0", [name], |r| r.get(0))?;
    if let [id] = same[..] {
        return Ok(id);
    }
    id_of(&add(w, &json!({ "kind": "company", "v": { "name": name } }))?, "id").map_err(Into::into)
}

fn bring_recent(w: &Work, deal: i64, ties: &[Row]) -> Out<()> {
    let sql = "SELECT DISTINCT a.id FROM activity_links l JOIN activities a ON a.id = l.activity
        WHERE l.record IN (SELECT value FROM json_each(?1)) AND a.type IN ('note', 'call', 'meeting', 'message') AND a.deleted_at IS NULL AND a.at BETWEEN ?2 AND ?3";
    let from: Vec<i64> = ties.iter().filter(|r| r.kind != "deal").map(|r| r.id).collect();
    for act in db::all(w.c, sql, (super::list_of(&from), w.cx.now - RECENT, w.cx.now), |r| r.get::<_, i64>(0))? {
        w.touch((ActivityLinks, act, deal))?;
        w.c.execute("INSERT OR IGNORE INTO activity_links (activity, record) VALUES (?1, ?2)", (act, deal))?;
    }
    Ok(())
}

pub fn edit(w: &Work, a: &Value) -> Res<Value> {
    let row = live(w.cx, w.c, id_of(a, "id")?)?;
    change(w, &row, &object(&a["set"]), &a["was"], None)?;
    Ok(json!({ "rec": rec(w.cx, w.c, row.id)?, "batch": w.batch }))
}

/// Changes values of a record. `was`: what the person saw before, to notice what changed meanwhile. `pos`: the place in the new stage.
pub fn change(w: &Work, row: &Row, set: &Map<String, Value>, was: &Value, pos: Option<f64>) -> Res<()> {
    let set = checked(w, row.kind, set)?;
    for (key, new) in &set {
        let now = &row.v[key];
        if was.get(key).is_some_and(|w| w != now) && now != new {
            return stop(json!({ "clash": { "field": key, "now": now, "now_text": value_text(w.cx, w.c, row.kind, key, now) } }));
        }
    }
    let mut after = row.clone();
    after.v.extend(set.clone());
    is_named(row.kind, &after.v, row.addresses.len() > 1)?;
    let stage = if set.contains_key("stage") { moves::stage_of(w, &set["stage"])? } else { None };
    if set.contains_key("stage") && stage.is_none() {
        return bad("stage", "bad.stage");
    }
    let stage = stage.filter(|s| Some(s.id) != row.int("stage"));
    if let Some(to) = &stage {
        let missing = moves::missing(&after, to);
        if !missing.is_empty() {
            return stop(json!({ "missing": missing, "stage": to.id }));
        }
    }
    for (key, new) in set.iter().filter(|(k, _)| *k != "stage") {
        if Some(key.as_str()) == address_key(row.kind) {
            addresses::set_main(w, row, new.as_str(), w.cx.how)?;
        } else {
            put(w, row.id, key, &row.v[key], new, w.cx.how)?;
        }
        if key == "owner" {
            new.as_str().map(|name| settings::remember(w, name)).transpose()?;
        }
    }
    match stage {
        Some(to) => moves::shift(w, row, &to, pos, set.get("close").is_some_and(|c| !c.is_null())),
        None => Ok(pos.map(|p| moves::put_at(w, row.id, p)).transpose().map(|_| ())?),
    }
}

/// One value for many. Records of the trash are left out.
pub fn bulk(w: &Work, a: &Value) -> Res<Value> {
    let field = s(a, "field");
    let rows: Vec<Row> = by_ids(w.cx, w.c, &query::chosen(w.cx, w.c, a)?)?.into_iter().filter(|r| r.deleted_at.is_none()).collect();
    let fits = |r: &Row| fields::get(r.kind, &field).is_some_and(|f| f.edit == Edit::Bulk);
    if !rows.iter().all(fits) {
        return bad(&field, "bad.field");
    }
    let mut set = Map::new();
    set.insert(field.clone(), a["value"].clone());
    let set = rows.first().map(|r| checked(w, r.kind, &set)).transpose()?.unwrap_or_default();
    let moving: Vec<&Row> = rows.iter().filter(|r| r.v[&field] != set[&field]).collect();
    if fields::get("deal", &field).is_some_and(|f| f.ty == Type::Stage) && !moving.is_empty() {
        let ids: Vec<i64> = moving.iter().map(|r| r.id).collect();
        moves::deal_move(w, &json!({ "ids": ids, "stage": set[&field] }))?;
    } else {
        for r in &moving {
            change(w, r, &set, &Value::Null, None)?;
        }
    }
    Ok(json!({ "n": moving.len(), "batch": w.batch }))
}

/// The records of `ids`, or why one of them cannot be changed.
pub fn all_live(w: &Work, ids: &[i64]) -> Res<Vec<Row>> {
    let rows = by_ids(w.cx, w.c, ids)?;
    match rows.iter().find(|r| r.deleted_at.is_some()) {
        Some(_) => stop(json!({ "gone": "trash" })),
        None => match ids.iter().find(|id| !rows.iter().any(|r| r.id == **id)) {
            Some(id) => stop(rows::missing(w.c, *id)?),
            None => Ok(rows),
        },
    }
}
