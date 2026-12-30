//! Removing and merging: always with a card that names what goes.
use super::edit::{activities, many, seen};
use super::plain::{change, cx, id, ids, name, names, record, records, store_run, value_text};
use crate::fields::{self, KINDS};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, tell};

pub const REMOVE: Edit = Edit {
    name: "customer_management_remove",
    does: "Moves things to the trash, where they stay for 90 days, or deletes them for good. customer_management_edit restores what is in the trash.",
    props: || {
        let numbers = |what: &str| json!({ "type": "array", "items": { "type": "integer" }, "description": what });
        json!({
            "records": { "type": "array", "items": { "type": ["integer", "string"] }, "maxItems": 500, "description": "Ids or names. To delete for good, only ids of the trash." },
            "activities": numbers("Ids of activities or tasks."), "files": numbers("Ids of files."), "series": { "type": "boolean", "description": "Optional: also the coming ones of a repeating task." }, "comment": { "type": "integer" },
        })
    },
    acts: &[
        Act { name: "records", does: "Moves contacts, companies or deals to the trash.", needs: &["records"], asks: true, covers: &["rec.trash"] },
        Act { name: "activities", does: "Moves activities or tasks to the trash, from every record they are on.", needs: &["activities", "series"], asks: true, covers: &["act.trash"] },
        Act { name: "files", does: "Moves files to the trash.", needs: &["files"], asks: true, covers: &["file.trash"] },
        Act { name: "comment", does: "Deletes a comment for good.", needs: &["comment"], asks: true, covers: &["comment.remove"] },
        Act { name: "purge", does: "Deletes what is in the trash for good, by the ids of customer_management_setup.", needs: &["records", "activities", "files"], asks: true, covers: &["rec.purge", "act.purge", "file.purge"] },
        Act { name: "sample", does: "Removes the made-up records and what was written on them.", needs: &[], asks: true, covers: &["sample.clear"] },
    ],
};

pub const MERGE: Edit = Edit {
    name: "customer_management_merge",
    does: "Joins two contacts or two companies into one, or says that two are not the same.",
    props: || {
        let one = json!({ "type": ["integer", "string"], "description": "Its id or its name." });
        json!({ "keep": one, "drop": one, "take": { "type": "array", "items": { "type": "string" }, "description": "Optional: fields whose value comes from `drop`. Without it the values of `keep` stay, and `drop` fills in the empty ones." } })
    },
    acts: &[
        Act { name: "merge", does: "Puts `drop` into `keep` with its activities, links, files and addresses. It cannot be taken apart again.", needs: &["keep", "drop", "take"], asks: true, covers: &["merge"] },
        Act { name: "not_same", does: "Marks the two as different, so that they are not offered as duplicates again.", needs: &["keep", "drop"], asks: false, covers: &["not_same"] },
    ],
};

pub fn plan(a: &Asked) -> Out<Plan> {
    match (a.tool == MERGE.name, a.action) {
        (true, "merge") => merge(a),
        (true, _) => {
            let (x, y) = pair(a)?;
            Ok(Plan::quiet(change(a.app, "not_same", json!({ "a": id(&x), "b": id(&y) }), "Marked as different.")))
        }
        (_, "records") => trash_records(a),
        (_, "activities") => {
            let all = activities(a, &ids(&a.args["activities"]))?;
            let titles: Vec<String> = all.iter().map(|t| t.1.clone()).collect();
            let on: i64 = all.iter().map(|t| t.2).sum();
            let mut rows = vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &titles)), (a.t("card.on_records", &[]), on.to_string())];
            if a.args["series"] == true {
                rows.push((a.t("card.note", &[]), a.t("card.series_note", &[])));
            }
            let ask = json!({ "ids": all.iter().map(|t| t.0).collect::<Vec<_>>(), "series": a.args["series"] == true });
            Ok(Plan::card(a.t("card.trash_activities", &[]), rows, &all, change(a.app, "act.trash", ask, format!("Moved {} to the trash.", all.len()))))
        }
        (_, "files") => {
            let all = in_table(a, "files", "name", "deleted_at IS NULL", &ids(&a.args["files"]))?;
            named(a, "card.trash_files", &all, "file.trash", format!("Moved {} files to the trash.", all.len()))
        }
        (_, "comment") => {
            let all = in_table(a, "comments", "body", "1", &ids(&a.args["comment"]))?;
            let rows = vec![(a.t("card.text", &[]), all[0].1.chars().take(200).collect())];
            Ok(Plan::card(a.t("card.comment", &[]), rows, &all, change(a.app, "comment.remove", json!({ "id": all[0].0 }), "Deleted the comment.")))
        }
        (_, "purge") => purge(a),
        _ => {
            let about = store_run(&cx(a.app), a.db, "sample.about", &json!({}))?;
            if about["n"] == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let mut rows = vec![(a.t("card.count", &[]), about["n"].to_string())];
            if about["mine"].as_i64() > Some(0) {
                rows.push((a.t("card.mine", &[]), about["mine"].to_string()));
            }
            Ok(Plan::card(a.t("card.sample", &[]), rows, &about.to_string(), change(a.app, "sample.clear", json!({}), "Removed the sample.")))
        }
    }
}

/// Id and text of rows of a table, all of which must be there.
fn in_table(a: &Asked, table: &str, text: &str, only: &str, ids: &[i64]) -> Out<Vec<(i64, String)>> {
    let one = |id: &i64| {
        let row = db::one(a.db, &format!("SELECT {text} FROM {table} WHERE id = ?1 AND {only}"), [id], |r| r.get::<_, String>(0))?;
        row.map(|t| (*id, t)).ok_or_else(|| tell(format!("There is no such {} {id}. Nothing was removed.", table.trim_end_matches('s'))))
    };
    if ids.is_empty() { Err(tell("Give the ids of what to remove. Nothing was removed.")) } else { ids.iter().map(one).collect() }
}

fn named(a: &Asked, title: &str, all: &[(i64, String)], method: &'static str, said: String) -> Out<Plan> {
    let each: Vec<String> = all.iter().map(|x| x.1.clone()).collect();
    let rows = vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &each))];
    Ok(Plan::card(a.t(title, &[]), rows, &all, change(a.app, method, json!({ "ids": all.iter().map(|x| x.0).collect::<Vec<_>>() }), said)))
}

fn trash_records(a: &Asked) -> Out<Plan> {
    let all = records(&cx(a.app), a.db, &a.args["records"], &KINDS)?;
    let list = json!(all.iter().map(id).collect::<Vec<_>>());
    let acts = db::count(a.db, ON_RECORDS, [list.to_string()])?;
    let mut rows = many(a, &all);
    rows.push((a.t("card.with_activities", &[]), acts.to_string()));
    rows.push((a.t("card.note", &[]), a.t("card.trash_note", &[])));
    let touches = (seen(&all), acts);
    Ok(Plan::card(a.t("card.trash", &[]), rows, &touches, change(a.app, "rec.trash", json!({ "ids": list }), format!("Moved {} records to the trash.", all.len()))))
}

/// Activities that no record outside the list has.
const ON_RECORDS: &str = "SELECT count(DISTINCT l.activity) FROM activity_links l JOIN activities a ON a.id = l.activity WHERE a.type <> 'auto' AND a.deleted_at IS NULL
    AND l.record IN (SELECT value FROM json_each(?1)) AND NOT EXISTS (SELECT 1 FROM activity_links o JOIN records r ON r.id = o.record WHERE o.activity = l.activity AND r.deleted_at IS NULL AND o.record NOT IN (SELECT value FROM json_each(?1)))";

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
