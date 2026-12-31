//! Checklists: the forms that inspections are made from.
use crate::form;
use crate::ready;
use crate::store::{self, Change, Cx, Rec, blocked};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::db;

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "ready" => {
            let row = |(key, group): &(&str, &str)| -> Rpc {
                Ok(json!({ "key": key, "name": ready::name(cx, key), "about": ready::about(cx, key), "items": form::size(&ready::form(cx, key)?), "group": group }))
            };
            Ok(json!({ "rows": ready::KEYS.iter().map(row).collect::<Out<Vec<_>>>()? }))
        }
        "ready.get" => {
            let (title, form) = starter(cx, &s(args, "key"))?;
            Ok(json!({ "title": title, "form": form }))
        }
        "checklist.save" => save(cx, args),
        "checklist.copy" => copy(cx, args),
        "checklist.archive" => {
            archived(archive(cx, "checklist", args, |_| true)?)
        }
        "checklist.delete" => {
            let mut n = 0;
            for id in store::ids(args) {
                n += i64::from(store::delete(cx, "checklist", id)?);
            }
            Ok(json!({ "n": n }))
        }
        _ => Err(not_found(method)),
    }
}

/// Hides or brings back the records of `args.ids`. Those that may not be hidden come back as the second value.
pub fn archive(cx: &Cx, kind: &str, args: &Value, may: impl Fn(&Rec) -> bool) -> Out<(i64, Vec<Value>)> {
    let on = args["on"] != false;
    let (mut n, mut failed) = (0, vec![]);
    for id in store::ids(args) {
        let Some(mut rec) = store::find(cx.c, kind, id)? else {
            failed.push(store::gone(id));
            continue;
        };
        if rec.archived == on {
            continue;
        }
        if on && !may(&rec) {
            failed.push(json!({ "id": id, "no": rec.no }));
            continue;
        }
        rec.archived = on;
        store::save(cx, &mut rec)?;
        store::log(cx, &rec, if on { "did.archived" } else { "did.restored" }, &json!({}), None)?;
        n += 1;
    }
    Ok((n, failed))
}

pub fn archived((n, failed): (i64, Vec<Value>)) -> Rpc {
    Ok(json!({ "n": n, "failed": failed }))
}

/// Name and form of a checklist that comes with the plugin.
pub fn starter(cx: &Cx, key: &str) -> Out<(String, Value)> {
    Ok((ready::name(cx, key), ready::form(cx, key)?))
}

/// The person's own checklist made from `key`, or a new one. Starting twice from the same one must not leave two copies.
pub fn from_starter(cx: &Cx, key: &str, sample: bool) -> Out<Rec> {
    let same = |r: &Rec| r.text("key") == key && !r.archived && r.sample == sample;
    if let Some(r) = store::all(cx.c, "checklist")?.into_iter().find(same) {
        return Ok(r);
    }
    let (title, form) = starter(cx, key)?;
    store::insert(cx, "checklist", "", &title, &json!({ "form": form, "key": key }), sample)
}

fn save(cx: &Cx, args: &Value) -> Rpc {
    let title = store::title(args, "title")?;
    let form = match form::check(&args["form"])? {
        Ok(form) => form,
        Err(vars) => return Ok(blocked("block.spec", vars)),
    };
    if args["id"].is_null() {
        let rec = store::insert(cx, "checklist", "", &title, &json!({ "form": form }), false)?;
        return Ok(json!({ "record": state(cx, &rec)? }));
    }
    let mut rec = store::asked(cx.c, "checklist", args)?;
    if store::stale(&rec, args) {
        return Ok(json!({ "conflict": state(cx, &rec)? }));
    }
    let (renamed, changed) = (rec.title != title, rec.data["form"] != form);
    if renamed || changed {
        let old = std::mem::replace(&mut rec.title, title.clone());
        let before = form::size(&rec.data["form"]);
        rec.data["form"] = form;
        store::save(cx, &mut rec)?;
        if renamed {
            store::log(cx, &rec, "did.changed", &json!({}), Some(Change { field: "field.title", old: Some(old), new: Some(title) }))?;
        }
        if changed {
            let now = form::size(&rec.data["form"]);
            store::log(cx, &rec, "did.changed", &json!({}), Some(Change { field: "field.form", old: Some(before.to_string()), new: Some(now.to_string()) }))?;
        }
    }
    Ok(json!({ "record": state(cx, &rec)? }))
}

fn copy(cx: &Cx, args: &Value) -> Rpc {
    let (title, form, sample) = if args["id"].is_null() {
        let (title, form) = starter(cx, &s(args, "key"))?;
        (title, form, false)
    } else {
        let r = store::asked(cx.c, "checklist", args)?;
        let title: String = cx.t("ready.copy_of", &[("name", r.title.clone())]).chars().take(store::TITLE_MAX).collect();
        (title, r.data["form"].clone(), r.sample)
    };
    let mut data = json!({ "form": form });
    if args["id"].is_null() {
        data["key"] = args["key"].clone();
    }
    let rec = store::insert(cx, "checklist", "", &title, &data, sample)?;
    Ok(json!({ "record": state(cx, &rec)? }))
}

fn used(cx: &Cx, id: i64) -> Out<i64> {
    Ok(db::count(cx.c, "SELECT count(*) FROM records WHERE kind = 'inspection' AND json_extract(data, '$.checklist.id') = ?1", params![id])?)
}

fn state(cx: &Cx, rec: &Rec) -> Rpc {
    let mut out = rec.json();
    out["used"] = json!(used(cx, rec.id)?);
    Ok(out)
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    state(cx, &store::asked(cx.c, "checklist", args)?)
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["f"];
    let all = store::all(cx.c, "checklist")?;
    let count = all.iter().filter(|r| r.archived == (f["archived"] == true)).count();
    let mut recs: Vec<&Rec> = all.iter().filter(|r| store::shown(f, r)).collect();
    recs.retain(|r| store::found(&args["q"], &[&r.title, r.data["form"]["description"].as_str().unwrap_or_default()]));
    if args["sort"] == "title" {
        recs.sort_by_key(|r| r.title.to_lowercase());
    }
    let row = |r: &&Rec| -> Rpc {
        let (mut out, form) = (r.base(), &r.data["form"]);
        out["items"] = json!(form::size(form));
        out["approval"] = form["approval"].clone();
        out["description"] = form["description"].clone();
        out["used"] = json!(used(cx, r.id)?);
        Ok(out)
    };
    let rows = recs.iter().map(row).collect::<Out<Vec<_>>>()?;
    Ok(store::page(rows, args, json!({ "counts": { "all": count }, "options": {} })))
}

/// The checklist an inspection starts from: one of the person's own, or `key` of one that comes with the plugin.
pub fn chosen(cx: &Cx, args: &Value, sample: bool) -> Out<Rec> {
    if let Some(id) = args["checklist"].as_i64() {
        return store::get(cx.c, "checklist", id);
    }
    let key = s(args, "key");
    if key.is_empty() { Err(user("error.required")) } else { from_starter(cx, &key, sample) }
}
