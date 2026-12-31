//! Merging, the trash, and taking changes back.
use super::plain::{change, cx, id, ids, name, names, record, store_run, value_text};
use super::records::{ON_RECORDS, seen};
use crate::fields;
use crate::more::import;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, tell};

pub const MERGE: Edit = Edit {
    name: "customer_management_merge",
    does: "Joins two contacts or two companies into one, or says that two are not the same.",
    props: || {
        let one = json!({ "type": ["integer", "string"], "description": "Its id as a number, or its name." });
        json!({ "keep": one, "drop": one, "take": { "type": "array", "items": { "type": "string" }, "description": "Optional: fields whose value comes from `drop`. Without it the values of `keep` stay, and `drop` fills in the empty ones." } })
    },
    acts: &[
        Act { name: "merge", does: "Puts `drop` into `keep` with its activities, links, files and addresses. It cannot be taken apart again.", needs: &["keep", "drop", "take"], asks: true, covers: &["merge"] },
        Act { name: "not_same", does: "Marks the two as different, so that they are not offered as duplicates again.", needs: &["keep", "drop"], asks: false, covers: &["not_same"] },
    ],
};

pub const TRASH: Edit = Edit {
    name: "customer_management_edit_trash",
    does: "What is in the trash, by the ids of customer_management_trash.",
    props: || {
        let numbers = |what: &str| json!({ "type": "array", "items": { "type": "integer" }, "maxItems": 500, "description": format!("Optional: ids of {what}.") });
        json!({ "records": numbers("contacts, companies and deals"), "activities": numbers("activities and to-dos"), "files": numbers("files") })
    },
    acts: &[
        Act { name: "restore", does: "Brings it back.", needs: &["records", "activities", "files"], asks: false, covers: &["rec.restore", "act.restore", "file.restore"] },
        Act { name: "purge", does: "Deletes it for good.", needs: &["records", "activities", "files"], asks: true, covers: &["rec.purge", "act.purge", "file.purge"] },
    ],
};

pub const UNDO: Edit = Edit {
    name: "customer_management_undo",
    does: "Takes changes back.",
    props: || json!({ "batch": { "type": "string", "description": "From the answer of the change." }, "line": { "type": "integer", "description": "The id of a line of `history` of customer_management_read." } }),
    acts: &[
        Act { name: "change", does: "Takes a whole change back by its `batch`. What somebody changed after it stays.", needs: &["batch"], asks: false, covers: &["undo"] },
        Act { name: "value", does: "Puts one value back to what it was before a line of the history.", needs: &["line"], asks: false, covers: &["rec.revert"] },
    ],
};

pub fn plan(a: &Asked) -> Out<Plan> {
    match a.action {
        "merge" => merge(a),
        "not_same" => {
            let (x, y) = pair(a)?;
            Ok(Plan::quiet(change(a.app, "not_same", json!({ "a": id(&x), "b": id(&y) }), "Marked as different.")))
        }
        "restore" => restore(a),
        "purge" => purge(a),
        "value" => {
            let line = a.args["line"].as_i64().ok_or_else(|| tell("`line` must be the id of a line of the history."))?;
            Ok(Plan::quiet(change(a.app, "rec.revert", json!({ "history": line }), "Put the value back.")))
        }
        _ => {
            let batch = a.args["batch"].as_str().filter(|b| !b.is_empty()).ok_or_else(|| tell("`batch` must be the one of an earlier change."))?;
            if batch.starts_with(import::BATCH) {
                return Err(tell("This is an import. The action `undo` of customer_management_import takes it back."));
            }
            Ok(Plan::quiet(change(a.app, "undo", json!({ "batch": batch }), "Taken back.")))
        }
    }
}

fn restore(a: &Asked) -> Out<Plan> {
    let given: Vec<(&'static str, Vec<i64>)> = [("rec.restore", "records"), ("act.restore", "activities"), ("file.restore", "files")].map(|(m, k)| (m, ids(&a.args[k]))).into_iter().filter(|g| !g.1.is_empty()).collect();
    if given.is_empty() {
        return Err(tell("Give the ids of what to restore in `records`, `activities` or `files`."));
    }
    let works: Vec<_> = given.into_iter().map(|(method, ids)| change(a.app, method, json!({ "ids": ids }), "")).collect();
    Ok(Plan::quiet(move |c| {
        let mut n = 0;
        for work in works {
            n += work(c)?["result"]["n"].as_i64().unwrap_or(0);
        }
        plugin_kit::tools::done(format!("Restored {n}."), json!({ "n": n }))
    }))
}

fn purge(a: &Asked) -> Out<Plan> {
    let trash = store_run(&cx(a.app), a.db, "trash", &json!({}))?;
    let mut all = vec![];
    for (key, what, method) in [("records", "record", "rec.purge"), ("activities", "activity", "act.purge"), ("files", "file", "file.purge")] {
        for id in ids(&a.args[key]) {
            let row = trash["rows"].as_array().into_iter().flatten().find(|r| r["what"] == what && r["id"] == id);
            let name = row.and_then(|r| r["name"].as_str()).ok_or_else(|| tell(format!("The {what} {id} is not in the trash. Nothing was deleted.")))?;
            all.push((method, id, name.to_string()));
        }
    }
    if all.is_empty() {
        return Err(tell("Give the ids of what to delete for good. Nothing was deleted."));
    }
    let of = |method: &str| all.iter().filter(|x| x.0 == method).map(|x| x.1).collect::<Vec<i64>>();
    let acts = db::count(a.db, ON_RECORDS, [json!(of("rec.purge")).to_string()])?;
    let each: Vec<String> = all.iter().map(|x| x.2.clone()).collect();
    let rows = vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &each)), (a.t("card.with_activities", &[]), acts.to_string()), (a.t("card.note", &[]), a.t("card.for_good", &[]))];
    let works: Vec<_> = ["rec.purge", "act.purge", "file.purge"].into_iter().map(|m| change(a.app, m, json!({ "ids": of(m) }), "")).collect();
    let touches = (all, acts);
    Ok(Plan::card(a.t("card.purge", &[]), rows, &touches, move |c| {
        let mut n = 0;
        for work in works {
            n += work(c)?["result"]["n"].as_i64().unwrap_or(0);
        }
        plugin_kit::tools::done(format!("Deleted {n} for good."), json!({ "n": n }))
    }))
}

fn pair(a: &Asked) -> Out<(Value, Value)> {
    let cx = cx(a.app);
    let keep = record(&cx, a.db, &a.args["keep"], &["contact", "company"])?;
    let drop = record(&cx, a.db, &a.args["drop"], &[keep["kind"].as_str().unwrap_or_default()])?;
    if keep["id"] == drop["id"] {
        return Err(tell("`keep` and `drop` are the same record."));
    }
    if keep["sample"] != drop["sample"] {
        return Err(tell("One of them is made up and the other is not, so they stay apart."));
    }
    Ok((keep, drop))
}

fn merge(a: &Asked) -> Out<Plan> {
    let (keep, drop) = pair(a)?;
    let kind = keep["kind"].as_str().unwrap_or_default();
    let mut take = Map::new();
    for key in a.args["take"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if fields::get(kind, key).is_none_or(|f| f.edit == fields::Edit::No) {
            return Err(tell(format!("A {kind} has no field `{key}` to take. Nothing was changed.")));
        }
        take.insert(key.into(), json!("drop"));
    }
    let stays = |key: &str| {
        let (own, other) = (&keep["v"][key], &drop["v"][key]);
        if (take.contains_key(key) && !other.is_null()) || own.is_null() { other } else { own }.clone()
    };
    let mut rows = vec![(a.t("card.keep", &[]), name(&keep)), (a.t("card.drop", &[]), name(&drop))];
    let filled = fields::of(kind).iter().filter(|f| f.edit != fields::Edit::No).map(|f| (f.key, stays(f.key))).filter(|(_, v)| !v.is_null());
    rows.extend(filled.map(|(k, v)| (a.t(&format!("field.{k}"), &[]), value_text(a, kind, k, &v))));
    let acts = db::count(a.db, "SELECT count(*) FROM activity_links l JOIN activities x ON x.id = l.activity WHERE l.record = ?1 AND x.type <> 'auto' AND x.deleted_at IS NULL", [id(&drop)])?;
    rows.push((a.t("card.moves_over", &[]), acts.to_string()));
    rows.push((a.t("card.note", &[]), a.t("card.merge_note", &[])));
    let ask = json!({ "keep": id(&keep), "drop": id(&drop), "take": take });
    let touches = (seen(&[keep.clone(), drop]), acts, ask.to_string());
    Ok(Plan::card(a.t("card.merge", &[]), rows, &touches, change(a.app, "merge", ask, format!("Merged into {}.", name(&keep)))))
}
