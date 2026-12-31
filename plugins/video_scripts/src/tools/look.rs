//! The tools that read, and the one that exports.
use super::*;
use crate::jobs::Desk;
use crate::{channels, common, export, home, scripts, talk, templates, texts, voices};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::tools::{done, tell};

/// Letters of a topic in a list.
const GIST: usize = 300;
const SAID: usize = 10;

pub fn run(desk: &Desk, app: &App, name: &str, args: &Value) -> Rpc {
    let look = match name {
        IDEAS => ideas,
        SCRIPTS => scripts_of,
        SOURCES => sources_of,
        VOICES => voices_of,
        TEMPLATES => templates_of,
        CHANNELS => channels_of,
        LOOK_UP => look_up,
        EXPORT => return exported(desk, app, args).map_err(plain),
        _ => written,
    };
    look(app, args).map_err(plain)
}

/// The part of a long text that begins at `from`.
fn piece(text: &str, args: &Value) -> Out<Value> {
    let (all, from) = (common::letters(text), args["from"].as_u64().unwrap_or(0) as usize);
    if from > 0 && from >= all {
        return Err(tell(format!("`from` is past the end: the text has {all} letters.")));
    }
    let part: String = text.chars().skip(from).take(PIECE).collect();
    let end = from + common::letters(&part);
    Ok(json!({ "text": part, "from": from, "letters": all, "next": (end < all).then_some(end) }))
}

fn pick(row: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().map(|k| (k.to_string(), row[*k].clone())).collect())
}

fn page(args: &Value) -> Value {
    json!({ "channel": args["channel"], "q": args["words"], "status": args["status"], "source": args["source"], "limit": PAGE, "offset": args["skip"] })
}

fn ideas(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if !args["id"].is_null() {
        let row = crate::ideas::get(app, &c, common::id(args, "id")?)?;
        return done(row["title"].as_str().unwrap_or_default(), json!({ "idea": row }));
    }
    let found = crate::ideas::list(app, &c, &page(args))?;
    let short = |row: &Value| {
        let mut out = pick(row, &["id", "title", "status", "source", "emoji", "length", "template", "rev", "sample"]);
        out["topic"] = json!(common::clip(row["topic"].as_str().unwrap_or_default(), GIST));
        out["times"] = row["from"]["times"].clone();
        out["script"] = row["script"]["id"].clone();
        out
    };
    let rows: Vec<Value> = found["rows"].as_array().into_iter().flatten().map(short).collect();
    done(format!("{} of {} ideas.", rows.len(), found["total"]), json!({ "ideas": rows, "total": found["total"], "more": found["more"] }))
}

/// A text without its words: where it stands and how long each section is.
fn frame(text: &Value) -> Value {
    let mut out = pick(text, &["n", "why", "sections"]);
    out["letters"] = json!(common::letters(text["text"].as_str().unwrap_or_default()));
    out["reads"] = text["measure"]["time"].clone();
    out
}

fn scripts_of(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if args["id"].is_null() {
        let found = scripts::list(app, &c, &page(args))?;
        let short = |row: &Value| {
            let mut out = pick(row, &["id", "title", "stage", "idea", "job", "updated", "rev", "sample"]);
            (out["reads"], out["meant"]) = (row["measure"]["time"].clone(), row["target"]["time"].clone());
            out
        };
        let rows: Vec<Value> = found["rows"].as_array().into_iter().flatten().map(short).collect();
        return done(format!("{} of {} scripts.", rows.len(), found["total"]), json!({ "scripts": rows, "total": found["total"], "more": found["more"] }));
    }
    let id = common::id(args, "id")?;
    let s = scripts::load(&c, id)?;
    let (rev, of) = (s.rev, |side: &str| json!({ "script": id, "side": side }));
    match args["part"].as_str() {
        None => {
            let all = scripts::get(app, &c, id)?;
            let mut out = pick(&all, &["id", "title", "topic", "angle", "channel", "idea", "stage", "template", "language", "length", "voice", "extra", "questions", "answers", "not_in_outline", "job", "updated", "rev", "sample"]);
            (out["outline"], out["script"]) = (frame(&all["outline"]), frame(&all["text"]));
            (out["meant"], out["sources"]) = (all["target"].clone(), all["sources"].clone());
            out["numbers_without_source"] = json!(all["numbers"].as_array().map_or(0, Vec::len));
            // What is written so far is in the versions once the writing is over.
            if let Some(job) = out["job"].as_object_mut() {
                job.remove("parts");
            }
            done(s.title, json!({ "script": out }))
        }
        Some(side @ ("outline" | "script")) => {
            let v = if args["n"].is_null() { texts::top(&c, id, side)? } else { texts::at(&c, id, side, common::id(args, "n")?)? };
            let mut out = piece(&v.text, args)?;
            (out["n"], out["rev"]) = (json!(v.n), json!(rev));
            done(if v.text.is_empty() { format!("The {side} is empty.") } else { format!("Version {} of the {side}.", v.n) }, out)
        }
        Some("versions") => {
            let rows = |side: &str| texts::versions(app, &c, &of(side)).map(|v| v["rows"].clone());
            done("Versions, the newest first.", json!({ "outline": rows("outline")?, "script": rows("script")?, "rev": rev }))
        }
        Some("hooks") => done("Beginnings for the script.", json!({ "hooks": talk::hooks(&c, id)?, "rev": rev })),
        Some("numbers") => done("Numbers that are in no source, answer or idea.", json!({ "numbers": texts::numbers(&c, &s, &texts::top(&c, id, "script")?.text)?, "rev": rev })),
        Some("talk") => {
            let all = talk::messages(&c, id)?;
            let end = all.len().saturating_sub(args["skip"].as_u64().unwrap_or(0) as usize);
            let start = end.saturating_sub(SAID);
            done("What was said beside the script. `skip` leaves out the last ones.", json!({ "messages": all[start..end], "more": start > 0 }))
        }
        _ => Err(tell("`part` must be outline, script, versions, hooks, talk or numbers. Leave it out for the settings.")),
    }
}

fn sources_of(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if !args["id"].is_null() {
        let id = common::id(args, "id")?;
        let mut out = piece(&sources::text(&c, id)?, args)?;
        out["source"] = sources::row(&c, id)?;
        return done(out["source"]["title"].as_str().unwrap_or_default(), out.clone());
    }
    let offset = args["skip"].as_i64().unwrap_or(0).max(0);
    let mut rows = if args["script"].is_null() {
        match channels::shown(&c, args)? {
            Some(channel) => sources::of_channel(&c, channel, args["starred"] == true, PAGE + 1, offset)?,
            None => vec![],
        }
    } else {
        let script = common::id(args, "script")?;
        scripts::load(&c, script)?;
        let all = sources::attached(&c, script)?;
        all.into_iter().filter(|s| args["starred"] != true || s["star"] == true).skip(offset as usize).take(PAGE as usize + 1).collect()
    };
    let more = rows.len() as i64 > PAGE;
    rows.truncate(PAGE as usize);
    let rows: Vec<Value> = rows.iter().map(|r| pick(r, &["id", "kind", "title", "url", "count", "star", "cut", "found", "used", "rev", "sample"])).collect();
    done(format!("{} sources.", rows.len()), json!({ "sources": rows, "more": more }))
}

fn voices_of(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if args["id"].is_null() {
        let rows = channels::shown(&c, args)?.map_or(Ok(vec![]), |channel| voices::rows(&c, channel))?;
        let short = |r: &Value| {
            let mut out = pick(r, &["id", "name", "is_default", "used", "rev", "sample"]);
            out["about"] = r["traits"]["about"].clone();
            out
        };
        return done(format!("{} voices.", rows.len()), json!({ "voices": rows.iter().map(short).collect::<Vec<_>>() }));
    }
    let mut row = voices::get(&c, common::id(args, "id")?)?;
    let writings: Vec<String> = row["writings"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    if let Some(n) = args["writing"].as_u64() {
        let text = (n as usize).checked_sub(1).and_then(|n| writings.get(n)).ok_or_else(|| tell(format!("This voice has {} writing samples, numbered from 1.", writings.len())))?;
        return done(format!("Writing sample {n}."), piece(text, args)?);
    }
    row["writings"] = json!(writings.iter().map(|w| json!({ "letters": common::letters(w), "begins": common::clip(w, 100) })).collect::<Vec<_>>());
    done(row["name"].as_str().unwrap_or_default(), json!({ "voice": row }))
}

fn templates_of(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let Some(id) = args["id"].as_str() else {
        let all: Vec<Value> = templates::all(app, &c)?.iter().map(templates::Template::row).collect();
        return done(format!("{} templates.", all.len()), json!({ "templates": all }));
    };
    let mut row = templates::full(app, &c, id)?;
    let body = row["body"].as_str().unwrap_or_default().to_string();
    row["body"] = piece(&body, args)?;
    done(row["name"].as_str().unwrap_or_default(), json!({ "template": row }))
}

fn whole_channel(c: &Connection, id: i64) -> Rpc {
    let (mut row, all) = (channels::get(c, id)?, channels::counts(c, id)?);
    row["holds"] = all;
    Ok(row)
}

fn channels_of(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if !args["id"].is_null() {
        let row = whole_channel(&c, common::id(args, "id")?)?;
        return done(row["name"].as_str().unwrap_or_default(), json!({ "channel": row }));
    }
    let open = channels::picked(&c)?;
    let short = |(id, _): &(i64, String)| {
        let mut out = pick(&whole_channel(&c, *id)?, &["id", "name", "about", "language", "holds", "rev", "sample"]);
        out["open"] = json!(open == Some(*id));
        Ok(out)
    };
    let rows = channels::names(&c)?.iter().map(short).collect::<Out<Vec<_>>>()?;
    let said = if rows.is_empty() { "No channel yet. The first idea or script makes one.".to_string() } else { format!("{} channels.", rows.len()) };
    done(said, json!({ "channels": rows }))
}

fn look_up(app: &App, args: &Value) -> Rpc {
    let found = crate::ideas::look(app, &json!({ "what": args["address"], "channel": args["channel"] }))?;
    done(format!("{} videos of {}.", found["videos"].as_array().map_or(0, Vec::len), found["name"].as_str().unwrap_or_default()), found)
}

fn exported(desk: &Desk, app: &App, args: &Value) -> Rpc {
    let made = export::make(app, args)?;
    let Some(file) = made["file"].as_str() else {
        return done("The text.", piece(made["text"].as_str().unwrap_or_default(), args)?);
    };
    let mut result = json!({ "name": made["name"] });
    if !desk.in_app() {
        result["path"] = json!(app.env().data.join(file));
    }
    Ok(json!({ "summary": format!("{} made.", made["name"].as_str().unwrap_or_default()), "result": result, "files": [file] }))
}

fn written(app: &App, _: &Value) -> Rpc {
    let (scripts, more) = home::written(app)?;
    done(format!("{} scripts.", scripts.len()), json!({ "scripts": scripts, "more": more }))
}
