//! Tables in and out.
use super::plain::{cx, english, filter, sorted, store_run};
use super::read::{conditions, sorting};
use crate::cx::{Cx, How};
use crate::fields::{self, KINDS};
use crate::more::{export, import};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, done, tell};

pub const IMPORT: Edit = Edit {
    name: "customer_management_import",
    does: "Brings in a table as text: CSV, or cells copied from a spreadsheet, with the column titles in the first line, at most 5,000 lines. Contacts are matched by email, companies by domain or name, deals are always new. An empty cell changes nothing.",
    props: || {
        json!({
            "text": { "type": "string" }, "what": { "type": "string", "enum": ["contact", "company", "both", "deal"], "description": "both: each line has a contact and their company." },
            "mode": { "type": "string", "enum": ["both", "new", "edit"], "description": "Optional. both: adds and changes, new: only adds, edit: only changes." },
            "columns": { "type": "array", "description": "Optional: only for columns whose title does not say it. An empty `field` leaves the column out.", "items": { "type": "object", "additionalProperties": false, "required": ["title", "field"],
                "properties": { "title": { "type": "string" }, "field": { "type": "string", "description": "kind.field, such as contact.email or deal.amount. A whole name goes to contact.first." }, "keep": { "type": "boolean", "description": "A value that is there stays." } } } },
            "batch": { "type": "string" },
        })
    },
    acts: &[
        Act { name: "check", does: "Tells what the import would do and where each column goes. Changes nothing.", needs: &["text", "what", "mode", "columns"], asks: false, covers: &["import.split", "import.map", "import.check"] },
        Act { name: "run", does: "Brings the table in. Call `check` first.", needs: &["text", "what", "mode", "columns"], asks: true, covers: &["import.run"] },
        Act { name: "undo", does: "Takes an import back by its `batch`. What somebody changed after it stays.", needs: &["batch"], asks: true, covers: &[] },
    ],
};

pub const EXPORT: Edit = Edit {
    name: "customer_management_export",
    does: "Writes contacts, companies or deals to a CSV file in the user's downloads.",
    props: || {
        json!({ "kind": { "type": "string", "enum": KINDS }, "q": { "type": "string", "description": "Optional: words that must be there." }, "where": conditions(), "sort": sorting(),
            "columns": { "type": "array", "items": { "type": "string" }, "description": "Optional: fields in order. All without it." } })
    },
    acts: &[Act { name: "csv", does: "Writes the file.", needs: &["kind", "q", "where", "sort", "columns"], asks: true, covers: &["export"] }],
};

pub fn plan(a: &Asked) -> Out<Plan> {
    match a.action {
        "csv" => csv(a),
        "undo" => undo(a),
        _ => bring_in(a),
    }
}

fn importer(a: &Asked) -> Cx {
    Cx { how: How::Import, ..cx(a.app) }
}

/// The numbers of the import itself, which is taken back. It reads before it writes, so alone it has to be the writer from the start.
fn look(cx: &Cx, c: &Connection, asked: &import::Asked) -> Out<Value> {
    let (begin, end) = if c.is_autocommit() { ("BEGIN IMMEDIATE", "ROLLBACK") } else { ("SAVEPOINT look", "ROLLBACK TO look; RELEASE look") };
    c.execute_batch(begin)?;
    let out = import::work(cx, c, asked, "");
    c.execute_batch(end)?;
    out
}

fn bring_in(a: &Asked) -> Out<Plan> {
    let cx = importer(a);
    let asked = import::Asked::of_text(a.app, a.args).map_err(|e| english(&cx, e))?;
    let counts = look(&cx, a.db, &asked)?;
    let place = |p: Option<&import::Place>| p.map(|p| format!("{}.{}", p.kind, p.key));
    if a.action == "check" {
        let columns: Vec<Value> = asked.columns().into_iter().map(|(title, p)| json!({ "title": title, "field": place(p) })).collect();
        return Ok(Plan::quiet(move |_| done("Nothing was changed. This is what the import would do.", json!({ "counts": counts, "columns": columns }))));
    }
    let shown = |p: Option<&import::Place>| p.map_or_else(|| a.t("card.left_out", &[]), |p| format!("{} · {}", a.t(&format!("kind.{}", p.kind), &[]), a.t(&format!("field.{}", p.key), &[])));
    let columns: Vec<String> = asked.columns().into_iter().map(|(title, p)| format!("{title} → {}", shown(p))).collect();
    let wrong = counts["wrong"].as_array().map_or(0, Vec::len);
    let mut rows: Vec<(String, String)> = ["added", "edited", "linked", "skipped"].iter().map(|k| (a.t(&format!("card.{k}"), &[]), counts[*k].to_string())).collect();
    rows.push((a.t("card.wrong", &[]), wrong.to_string()));
    rows.push((a.t("card.columns", &[]), columns.join("\n")));
    let touches = (counts.to_string(), columns, asked.rows.clone(), asked.mode.clone());
    Ok(Plan::card(a.t("card.import", &[]), rows, &touches, move |c| {
        let batch = format!("{}{}", import::BATCH, plugin_kit::unique());
        let mut out = import::work(&cx, c, &asked, &batch)?;
        out["batch"] = json!(batch);
        db::bump(c)?;
        done(format!("Added {}, changed {}.", out["added"], out["edited"]), out)
    }))
}

fn undo(a: &Asked) -> Out<Plan> {
    let batch = a.args["batch"].as_str().filter(|b| b.starts_with(import::BATCH)).ok_or_else(|| tell("`batch` must be the one an import gave."))?.to_string();
    let count = |table: &str| db::count(a.db, &format!("SELECT count(*) FROM {table} WHERE batch = ?1"), [&batch]);
    let made = count("records")?;
    let changed = db::count(a.db, "SELECT count(DISTINCT record) FROM history WHERE batch = ?1 AND record NOT IN (SELECT id FROM records WHERE batch = ?1)", [&batch])?;
    if made + changed == 0 {
        return Err(tell("There is nothing left of this import to take back."));
    }
    let rows = vec![(a.t("card.gone", &[]), made.to_string()), (a.t("card.put_back", &[]), changed.to_string()), (a.t("card.note", &[]), a.t("card.undo_note", &[]))];
    let touches = (batch.clone(), made, changed);
    Ok(Plan::card(a.t("card.import_undo", &[]), rows, &touches, super::plain::change(a.app, "undo", json!({ "batch": batch }), "Took the import back.")))
}

fn csv(a: &Asked) -> Out<Plan> {
    let cx = cx(a.app);
    let kind = a.args["kind"].as_str().filter(|k| KINDS.contains(k)).ok_or_else(|| tell("`kind` must be contact, company or deal."))?;
    if let Some(odd) = a.args["columns"].as_array().into_iter().flatten().find(|k| k.as_str().is_none_or(|k| fields::get(kind, k).is_none())) {
        return Err(tell(format!("A {kind} has no field {odd}. Nothing was written.")));
    }
    sorted(kind, &a.args["sort"])?;
    let ask = json!({ "kind": kind, "q": a.args["q"], "filter": filter(&cx, a.db, kind, &a.args["where"])?, "sort": a.args["sort"], "columns": a.args["columns"] });
    let total = store_run(&cx, a.db, "list", &json!({ "kind": kind, "q": ask["q"], "filter": ask["filter"], "size": 1 }))?["total"].clone();
    if total == 0 {
        return Err(tell("Nothing fits, so there is nothing to write."));
    }
    let columns: Vec<String> = export::columns(kind, &ask).iter().map(|f| a.t(&format!("field.{}", f.key), &[])).collect();
    let rows = vec![(a.t("card.of", &[]), a.t(&format!("kind.{kind}"), &[])), (a.t("card.count", &[]), total.to_string()), (a.t("card.columns", &[]), columns.join(", ")), (a.t("card.note", &[]), a.t("card.export_note", &[]))];
    let touches = (total.to_string(), ask.to_string());
    Ok(Plan::card(a.t("card.export", &[]), rows, &touches, move |c| {
        let out = export::write(&cx, c, &ask, &export::rows(&cx, c, &ask)?)?;
        Ok(json!({ "summary": format!("Wrote {} lines to {}.", out["n"], out["name"].as_str().unwrap_or_default()), "result": { "n": out["n"], "name": out["name"] }, "files": [out["file"]] }))
    }))
}
