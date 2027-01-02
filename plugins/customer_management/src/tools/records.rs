//! Contacts, companies and deals, with a tool for each. One at a time is changed at once, and customer_management_undo takes it back. Many
//! at once show a card.
use super::plain::{added, change, cx, id, name, names, record, records, stage, store_run, value_text, values};
use crate::fields::KINDS;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, tell};

const CHANGE: Act = Act { name: "change", does: "Changes values of one. null empties one.", needs: &["record", "values"], asks: false, covers: &["rec.edit"] };
const CHANGE_MANY: Act = Act { name: "change_many", does: "Gives many the same value. `values` holds one field.", needs: &["records", "values"], asks: true, covers: &["rec.bulk"] };
const LINK: Act = Act { name: "link", does: "Links it with records of another kind.", needs: &["record", "with"], asks: false, covers: &["link"] };
const UNLINK: Act = Act { name: "unlink", does: "Takes links away. The records stay.", needs: &["record", "with"], asks: false, covers: &[] };
const PRIMARY: Act = Act { name: "primary", does: "Makes a linked company the primary one.", needs: &["record", "company"], asks: false, covers: &["link.main"] };
const COPY: Act = Act { name: "copy", does: "Adds one with the values and links of another, without its email or domain, activities and files. `values` are set differently.", needs: &["record", "values"], asks: false, covers: &[] };
const DELETE: Act = Act { name: "delete", does: "Moves them to the trash, where they stay for 90 days.", needs: &["records"], asks: true, covers: &["rec.trash"] };
const ADDS: &[&str] = &["rec.add"];
const ADDRESSES: &[&str] = &["address"];
const BATCH: &str = "customer_management_undo takes a change back by the `batch` of its answer.";

pub const CONTACT: Edit = Edit {
    name: "customer_management_edit_contact",
    does: "The contacts: the people the user deals with. customer_management_find finds them.",
    props: || props("contact"),
    acts: &[
        Act { name: "add", does: "Adds a contact with a name or an email. When one with the same email is there, nothing is added and it is named.", needs: &["values", "with", "new_company"], asks: false, covers: ADDS },
        CHANGE,
        CHANGE_MANY,
        Act { name: "address", does: "Adds or removes an email, or makes one the main one (`how`).", needs: &["record", "address", "how"], asks: false, covers: ADDRESSES },
        LINK,
        UNLINK,
        PRIMARY,
        COPY,
        DELETE,
    ],
};

pub const COMPANY: Edit = Edit {
    name: "customer_management_edit_company",
    does: "The companies the user deals with. customer_management_find finds them.",
    props: || props("company"),
    acts: &[
        Act { name: "add", does: "Adds a company. When one with the same domain is there, nothing is added and it is named.", needs: &["values", "with", "from"], asks: false, covers: ADDS },
        CHANGE,
        CHANGE_MANY,
        Act { name: "address", does: "Adds or removes a domain, or makes one the main one (`how`).", needs: &["record", "address", "how"], asks: false, covers: ADDRESSES },
        LINK,
        UNLINK,
        COPY,
        DELETE,
    ],
};

pub const DEAL: Edit = Edit {
    name: "customer_management_edit_deal",
    does: "The deals on the board. customer_management_find finds them.",
    props: || props("deal"),
    acts: &[
        Act { name: "add", does: "Adds a deal.", needs: &["values", "with", "new_company"], asks: false, covers: ADDS },
        CHANGE,
        CHANGE_MANY,
        Act { name: "move", does: "Moves one deal to a stage. `values` fills in what the stage asks for. It goes on top, or before the deal `before`; within its own stage this changes the order.", needs: &["record", "stage", "values", "before"], asks: false, covers: &["deal.move"] },
        Act { name: "move_many", does: "Moves several deals to a stage.", needs: &["records", "stage", "values"], asks: true, covers: &[] },
        LINK,
        UNLINK,
        PRIMARY,
        COPY,
        DELETE,
    ],
};

fn props(kind: &str) -> Value {
    let one = |what: &str| json!({ "type": ["integer", "string"], "description": what });
    let many = |what: &str| json!({ "type": "array", "items": { "type": ["integer", "string"] }, "maxItems": 500, "description": what });
    let (fields, with) = match kind {
        "contact" => ("last, first, email, phone, mobile, job, city, lifecycle, status, role, owner, …", "companies and deals"),
        "company" => ("name, domain, website, industry, phone, city, employees, revenue in whole units, descr, …", "contacts and deals"),
        _ => ("name, stage by its name, amount in whole units, close YYYY-MM-DD, priority, dtype, next_step, descr, …", "companies and contacts"),
    };
    json!({
        "record": one(&format!("The {kind}: its id as a number, or its name.")), "records": many("Ids as numbers, or names."), "with": many(&format!("The {with} it belongs to: ids as numbers, or names. Optional for add.")),
        "values": { "type": "object", "description": format!("Fields and their values: {fields} customer_management_setup lists every field. {BATCH}") },
        "new_company": { "type": "string", "description": "Optional: a company to add with it, unless one of this name is there." }, "company": one("Its id as a number, or its name."),
        "from": { "type": "object", "additionalProperties": false, "required": ["plugin", "id"], "description": "Optional: the row of another plugin it was taken from, so that it is not offered again.",
            "properties": { "plugin": { "type": "string", "enum": ["sales_ledger", "quotes_invoices"] }, "id": { "type": "string" } } },
        "address": { "type": "string" }, "how": { "type": "string", "enum": ["add", "remove", "main"] },
        "stage": { "type": "string", "description": "Its name." }, "before": one("Optional: the deal it goes in front of, or `end`."),
    })
}

pub fn plan(a: &Asked, kind: &'static str) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    let one = || record(&cx, c, &args["record"], &[kind]);
    let quiet = |method: &'static str, ask: Value, said: String| Ok(Plan::quiet(change(a.app, method, ask, said)));
    match a.action {
        "add" => {
            let ask = json!({ "kind": kind, "v": values(&cx, c, kind, &args["values"])?, "links": with(a, kind)?, "new_company": args["new_company"],
                "source": { "plugin": args["from"]["plugin"], "row": args["from"]["id"] } });
            Ok(added(a.app, "Added", ask))
        }
        "change" => {
            let (rec, set) = (one()?, values(&cx, c, kind, &args["values"])?);
            if set.is_empty() {
                return Err(tell("`values` names nothing to change."));
            }
            quiet("rec.edit", json!({ "id": id(&rec), "set": set }), format!("Changed {}.", name(&rec)))
        }
        "change_many" => change_many(a, kind),
        "address" => {
            let rec = one()?;
            let (how, address) = (&args["how"], &args["address"]);
            if how.is_null() || address.is_null() {
                return Err(tell("Give `address` and `how`. Nothing was changed."));
            }
            quiet("address", json!({ "id": id(&rec), "op": how, "value": address }), format!("Changed the addresses of {}.", name(&rec)))
        }
        "move" => move_one(a),
        "move_many" => move_many(a),
        "link" | "unlink" => {
            let (rec, to) = (one()?, with(a, kind)?);
            if to.is_empty() {
                return Err(tell("`with` must name what to link it with. Nothing was changed."));
            }
            let said = format!("{} {} records with {}.", if a.action == "link" { "Linked" } else { "Unlinked" }, to.len(), name(&rec));
            quiet("link", json!({ "a": id(&rec), "b": to, "on": a.action == "link" }), said)
        }
        "primary" => {
            let (rec, company) = (one()?, record(&cx, c, &args["company"], &["company"])?);
            quiet("link.main", json!({ "id": id(&rec), "company": id(&company) }), format!("{} is the primary company of {}.", name(&company), name(&rec)))
        }
        "copy" => copy(a, kind),
        _ => trash(a, kind),
    }
}

/// The ids of `with`, which are of the other kinds.
fn with(a: &Asked, kind: &str) -> Out<Vec<i64>> {
    let others: Vec<&str> = KINDS.into_iter().filter(|k| *k != kind).collect();
    if a.args["with"].as_array().is_none_or(Vec::is_empty) { Ok(vec![]) } else { Ok(records(&cx(a.app), a.db, &a.args["with"], &others)?.iter().map(id).collect()) }
}

fn move_one(a: &Asked) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    let deal = record(&cx, c, &args["record"], &["deal"])?;
    let mut ask = json!({ "ids": [id(&deal)], "stage": stage(c, &args["stage"])?, "fill": values(&cx, c, "deal", &args["values"])? });
    if args["before"] == "end" {
        ask["before"] = Value::Null;
    } else if !args["before"].is_null() {
        ask["before"] = json!(id(&record(&cx, c, &args["before"], &["deal"])?));
    }
    Ok(Plan::quiet(change(a.app, "deal.move", ask, format!("Moved {} to {}.", name(&deal), args["stage"].as_str().unwrap_or_default()))))
}

fn move_many(a: &Asked) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    let deals = records(&cx, c, &args["records"], &["deal"])?;
    let to = stage(c, &args["stage"])?;
    let ask = json!({ "ids": deals.iter().map(id).collect::<Vec<_>>(), "stage": to, "fill": values(&cx, c, "deal", &args["values"])? });
    let mut rows = many(a, &deals);
    rows.push((a.t("field.stage", &[]), value_text(a, "deal", "stage", &json!(to))));
    rows.extend(changes(a, "deal", &ask["fill"]));
    let touches = (seen(&deals), ask.to_string());
    Ok(Plan::card(a.t("card.move", &[]), rows, &touches, change(a.app, "deal.move", ask, format!("Moved {} deals.", deals.len()))))
}

/// How many records, and the first of them.
pub fn many(a: &Asked, all: &[Value]) -> Vec<(String, String)> {
    let each: Vec<String> = all.iter().map(name).collect();
    vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &each))]
}

/// What a card showed of the records: when one of them changes, the approval no longer holds.
pub fn seen(all: &[Value]) -> Vec<String> {
    all.iter().map(|r| format!("{} {} {}", r["id"], r["v"], r["deleted_at"])).collect()
}

/// The values a card is about to set, by the names the person knows them by.
fn changes(a: &Asked, kind: &str, set: &Value) -> Vec<(String, String)> {
    set.as_object().into_iter().flatten().map(|(k, v)| (a.t(&format!("field.{k}"), &[]), value_text(a, kind, k, v))).collect()
}

fn change_many(a: &Asked, kind: &str) -> Out<Plan> {
    let cx = cx(a.app);
    let all = records(&cx, a.db, &a.args["records"], &[kind])?;
    let set = values(&cx, a.db, kind, &a.args["values"])?;
    let Some((field, value)) = set.iter().next().filter(|_| set.len() == 1) else { return Err(tell("`values` must hold exactly one field. Nothing was changed.")) };
    let mut rows = many(a, &all);
    rows.extend(changes(a, kind, &json!(set)));
    let touches = (seen(&all), json!(set).to_string());
    let ask = json!({ "ids": all.iter().map(id).collect::<Vec<_>>(), "field": field, "value": value });
    Ok(Plan::card(a.t("card.values", &[]), rows, &touches, change(a.app, "rec.bulk", ask, format!("Changed `{field}` of {} records.", all.len()))))
}

fn copy(a: &Asked, kind: &str) -> Out<Plan> {
    let cx = cx(a.app);
    let rec = record(&cx, a.db, &a.args["record"], &[kind])?;
    let mut v = rec["v"].as_object().cloned().unwrap_or_default();
    v.retain(|k, x| !["email", "domain"].contains(&k.as_str()) && !x.is_null());
    v.extend(values(&cx, a.db, kind, &a.args["values"])?);
    let ties = store_run(&cx, a.db, "record", &json!({ "id": id(&rec) }))?["ties"].clone();
    let links: Vec<&Value> = KINDS.iter().flat_map(|k| ties[*k].as_array().into_iter().flatten()).map(|t| &t["id"]).collect();
    let main = rec["primary"]["id"].as_i64().filter(|_| rec["primary"]["kind"] == "company");
    Ok(added(a.app, "Added the copy", json!({ "kind": kind, "v": v, "links": links, "main": main })))
}

fn trash(a: &Asked, kind: &str) -> Out<Plan> {
    let all = records(&cx(a.app), a.db, &a.args["records"], &[kind])?;
    let list = json!(all.iter().map(id).collect::<Vec<_>>());
    let acts = db::count(a.db, ON_RECORDS, [list.to_string()])?;
    let mut rows = many(a, &all);
    rows.push((a.t("card.with_activities", &[]), acts.to_string()));
    rows.push((a.t("card.note", &[]), a.t("card.trash_note", &[])));
    let touches = (seen(&all), acts);
    Ok(Plan::card(a.t("card.trash", &[]), rows, &touches, change(a.app, "rec.trash", json!({ "ids": list }), format!("Moved {} to the trash.", all.len()))))
}

/// Activities that no record outside the list has.
pub const ON_RECORDS: &str = "SELECT count(DISTINCT l.activity) FROM activity_links l JOIN activities a ON a.id = l.activity WHERE a.type <> 'auto' AND a.deleted_at IS NULL
    AND l.record IN (SELECT value FROM json_each(?1)) AND NOT EXISTS (SELECT 1 FROM activity_links o JOIN records r ON r.id = o.record WHERE o.activity = l.activity AND r.deleted_at IS NULL AND o.record NOT IN (SELECT value FROM json_each(?1)))";
