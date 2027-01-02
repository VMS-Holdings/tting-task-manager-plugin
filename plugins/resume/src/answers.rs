//! The answers of the tools that read, and of the one that makes a file.
use crate::app::App;
use crate::doc::{Doc, KINDS, NO_DATES, fields, has_did};
use crate::edit::No;
use crate::paper::{self, looks};
use crate::rpc::{Fault, Rpc};
use crate::shape::tell;
use crate::{clean, db, exchange, export, lint, ops, show, store};
use serde_json::{Map, Value, json};

pub fn explain(no: No) -> Fault {
    let p = match no {
        No::Fault(Fault(_, key)) if key == "error.resume_gone" => return tell("No resume has this number. Read resume_list."),
        No::Fault(Fault(_, key)) if key == "error.sorted" => return tell("This section is sorted by date, so its entries cannot be moved. Turn `by_date` off with the action `section` of resume_edit first."),
        No::Fault(Fault(_, key)) if key == "error.version_gone" => return tell("No such version. Read them with resume_versions."),
        No::Fault(Fault(_, key)) if key == "error.take" => return tell("One of these is in the resume already or is not there any more. Read resume_from_job_applications again. Nothing was saved."),
        No::Fault(f) => return f,
        No::Problem(p) => p,
    };
    let place = p["part"].as_str().map(|v| format!(" ({v})")).unwrap_or_default();
    let names = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("`, `");
    tell(match p["kind"].as_str().unwrap_or_default() {
        "required" => format!("These must not be empty{place}: `{}`. Nothing was saved.", names(&p["fields"])),
        "long" => {
            let n = p["n"].as_u64().map(|n| format!(" (sentence {n}, counted from 0)")).unwrap_or_default();
            format!("`{}`{n} is {} letters too long{place}; it may have {}. Nothing was saved.", p["field"].as_str().unwrap_or_default(), p["over"], p["max"])
        }
        "many" => format!("At most {} are allowed{place}. Nothing was saved.", p["max"]),
        "conflict" => format!("This was changed after you read it, so nothing was saved. Its `rev` is {} now. Read it again with resume_get and decide anew.", p["rev"]),
        _ => "This entry was removed. Read the resume again with resume_get.".into(),
    })
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

pub fn resumes(app: &App) -> Rpc {
    let list = show::state(&app.db()?)?["list"].take();
    done(format!("{} resumes.", list.as_array().map_or(0, Vec::len)), json!({ "resumes": list }))
}

fn parts(doc: &Doc, only: Option<&Vec<Value>>) -> Map<String, Value> {
    let asked = |part: &str| only.is_none_or(|o| o.iter().any(|x| x == part));
    let whole = [("contact", json!(doc.contact)), ("summary", json!(doc.summary)), ("look", json!(doc.look))];
    let mut out: Map<String, Value> = whole.into_iter().filter(|(part, _)| asked(part)).map(|(part, v)| (part.to_string(), v)).collect();
    out.insert("sections".into(), doc.sections.iter().filter(|s| asked(&s.kind)).map(|s| json!(s)).collect());
    out
}

pub fn get(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let r = store::load(&c, args["resume"].as_i64().unwrap_or(0)).map_err(|f| explain(f.into()))?;
    let doc = &r.doc;
    let mut out = parts(doc, args["sections"].as_array());
    let found = &lint::whole(doc);
    let check: Map<String, Value> = items(&out["sections"])
        .flat_map(|s| items(&s["entries"]).map(move |e| (format!("{}/{}", s["kind"].as_str().unwrap_or_default(), e["id"]), &found[e["id"].to_string()]["bad"])))
        .filter(|(_, bad)| items(bad).next().is_some())
        .map(|(part, bad)| (part, bad.clone()))
        .collect();
    let paper = paper::lay(&ops::on_paper(&c, &r)?, show::PAGES);
    let more = json!({ "resume": r.id, "about": doc.about, "sample": r.sample, "pages": paper.n, "has_photo": store::has_photo(&c, r.id)?, "blanks": show::blanks(doc), "check": check,
        "can_undo": store::steps(&c, r.id, "undo")?, "can_redo": store::steps(&c, r.id, "redo")? });
    out.extend(more.as_object().cloned().unwrap_or_default());
    let unsaved: Map<String, Value> = store::drafts(&c, &r)?.into_iter().map(|(part, mut d)| (part, d["body"].take())).collect();
    if !unsaved.is_empty() {
        out.insert("unsaved_in_the_form".into(), unsaved.into());
    }
    done(format!("Resume `{}`, {} pages.", doc.about.name, paper.n), out.into())
}

fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// Without `version`, the list of them.
pub fn versions(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let id = args["resume"].as_i64().unwrap_or(0);
    store::load(&c, id).map_err(|f| explain(f.into()))?;
    let Some(version) = args["version"].as_i64() else {
        let list = store::versions(&c, id)?;
        return done(format!("{} versions.", list.len()), json!({ "resume": id, "versions": list }));
    };
    let doc = store::version(&c, id, version).map_err(|f| explain(f.into()))?;
    let mut out = parts(&doc, None);
    out.insert("about".into(), json!(doc.about));
    done("What this version said.", json!({ "resume": id, "version": version, "was": out }))
}

pub fn choices(app: &App) -> Rpc {
    let env = app.env();
    let t = |key: String| env.texts.t(&env.lang, &key, &[]);
    let templates: Vec<Value> = looks::TEMPLATES
        .iter()
        .map(|x| json!({ "template": x.key, "name": t(format!("template.{}.name", x.key)), "about": t(format!("template.{}.about", x.key)), "group": x.group, "font": x.font, "accent": x.accent, "ink": x.ink }))
        .collect();
    let sections: Vec<Value> = KINDS
        .iter()
        .map(|k| {
            let must: Vec<&str> = fields(k).iter().filter_map(|f| f.strip_suffix('*')).collect();
            let all: Map<String, Value> = crate::edit::field_names(k).map(|f| (f.to_string(), json!(clean::max_of(k, f)))).collect();
            json!({ "section": k, "name": t(format!("section.{k}")), "fields_and_longest": all, "must_be_filled": must, "has_did": has_did(k), "has_dates": !NO_DATES.contains(k) })
        })
        .collect();
    let fonts: Map<String, Value> = looks::FONTS.iter().map(|f| (f.to_string(), json!(t(format!("font.{f}"))))).collect();
    let c = app.db()?;
    done(
        "Templates, fonts, colors and sections.",
        json!({ "templates": templates, "starred": store::view(&c)?.get("starred"), "used_last": db::setting(&c, "recent")?, "fonts": fonts, "accents": looks::ACCENTS, "inks": looks::INKS, "sections": sections, "relation_of_a_reference": ["personal", "work"],
            "longest": { "name": clean::NAME_MAX, "summary": clean::SUMMARY_MAX, "sentence": clean::DID_MAX, "sentences_in_an_entry": clean::DIDS_MAX, "entries_in_a_section": clean::ENTRIES_MAX, "resumes": clean::RESUMES_MAX } }),
    )
}

pub fn file(app: &App, args: &Value, outside: bool) -> Rpc {
    let id = args["resume"].as_i64().unwrap_or(0);
    let kind = args["kind"].as_str().unwrap_or_default();
    let c = app.db()?;
    let r = store::load(&c, id).map_err(|f| explain(f.into()))?;
    let found = show::before_export(&c, &r)?;
    let blanks = found["blanks"].as_array().map_or(0, Vec::len);
    if found["over"] == true {
        return Err(tell("This resume is longer than 10 pages, so no file was made. Shorten or hide some entries."));
    }
    if !ops::has_words(&r.doc) {
        return Err(tell("This resume is still empty, so no file was made."));
    }
    if blanks > 0 && args["allow_blanks"] != true {
        return done(format!("No file was made: [__] is left in {blanks} places."), json!({ "made": false, "blanks": found["blanks"] }));
    }
    let file = export::make(app, id, kind).map_err(|f| tell(if f.1 == "error.storage" { "The file could not be written on this computer." } else { "The file could not be made." }))?;
    let mut said = format!("{} made.", file.rsplit('/').next().unwrap_or_default());
    for (key, words) in [("drafts", "Some text in the form is not saved and is not in the file."), ("missing", "Some letters have no shape in any font and are left out.")] {
        if found[key].as_array().is_some_and(|a| !a.is_empty()) {
            said = format!("{said} {words}");
        }
    }
    let mut result = json!({ "made": true, "blanks": found["blanks"], "missing_letters": found["missing"], "name_is_empty": found["name_empty"] });
    if outside {
        result["path"] = json!(app.env().data.join(&file));
    }
    Ok(json!({ "summary": said, "result": result, "files": [file] }))
}

pub fn from_jobs(app: &App, args: &Value) -> Rpc {
    let doc = store::load(&app.db()?, args["resume"].as_i64().unwrap_or(0)).map_err(|f| explain(f.into()))?.doc;
    let mut seen = exchange::experiences(app)?;
    let Some(rows) = seen["rows"].as_array_mut() else {
        return done("The Job applications plugin is not there, or it has no experiences to take.", json!({ "experiences": [] }));
    };
    for row in rows.iter_mut() {
        row["taken"] = json!(exchange::taken(&doc, row["id"].as_str().unwrap_or_default()));
    }
    done(format!("{} experiences.", rows.len()), json!({ "experiences": seen["rows"], "read_on": seen["read_on"].as_i64().map(exchange::day) }))
}

pub fn careers(app: &App) -> Rpc {
    let all = exchange::careers(&app.db()?)?;
    done(format!("{} jobs.", all["careers"].as_array().map_or(0, Vec::len)), all)
}

