//! The port log: read into a draft, looked at by a person, then put into the calculation.
use crate::doc::{TIMES, list, port, port_mut, text};
use crate::num;
use crate::sof::{self, Found, Section, Source, What};
use crate::{ask, begin, calc, doc, edit, store, view};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

const MOST_TEXT: usize = 40_000;
const MOST_FILE: usize = 10 * 1024 * 1024;
const MOST_PAGES: usize = 20;

const PROMPT: &str = "Read this statement of facts (port log) of a ship. Give one entry for each event, port by port, in the order of the text.\n\
    - times: `arrived` (arrival at the port or its waiting place), `nor` (notice of readiness tendered), `nor_ok` (notice of readiness accepted), `start` (only where the text says that laytime commenced: commencement of loading or discharging is a `work` record), `end` (laytime ended; when it is not written, the completion of all loading or discharging).\n\
    - records: `stop` when cargo work stood still (rain, strike, breakdown), `delay` when it was slowed down or waited, `work` for cargo work, and `other` when you cannot tell.\n\
    - Times are `YYYY-MM-DD HH:MM` on a 24 hour clock, as written, without a change of time zone. 24:00 is 00:00 of the next day. An end before its start is on the next day. When no year is written, take the one that `near` is closest to.\n\
    - Leave `to` empty when neither an end nor a length is written. Never guess a time.\n\
    - why: the reason in the words of the text, without date and times.\n\
    - quote: the whole line the entry is taken from, copied letter by letter.\n\
    - port name: as written, or empty.";

fn schema(with_text: bool) -> Value {
    let t = || json!({ "type": "string" });
    let time = json!({ "key": { "type": "string", "enum": TIMES }, "at": t(), "quote": t() });
    let record = json!({ "kind": { "type": "string", "enum": ["stop", "delay", "work", "other"] }, "from": t(), "to": t(), "why": t(), "quote": t() });
    let mut all = json!({ "ports": ask::list_of(json!({ "name": t(), "times": ask::list_of(time), "records": ask::list_of(record) })) });
    if with_text {
        all["text"] = t();
    }
    ask::strict(all)
}

enum File {
    Text(String),
    Picture(&'static str),
}

/// What the bytes are, whatever the name says.
fn sniff(body: &[u8]) -> Out<File> {
    if body.starts_with(b"%PDF-") {
        let pages = body.windows(6).enumerate().filter(|(i, w)| *w == b"/Type/" && page_at(body, i + 5) || *w == b"/Type " && page_at(body, i + 6)).count();
        return if pages > MOST_PAGES { Err(user("error.limit_file")) } else { Ok(File::Picture("application/pdf")) };
    }
    if body.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(File::Picture("image/png"));
    }
    if body.starts_with(b"\xff\xd8\xff") {
        return Ok(File::Picture("image/jpeg"));
    }
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16(&body[2..].as_chunks::<2>().0.iter().map(|c| of(*c)).collect::<Vec<_>>()).ok();
    let read = match body {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => std::str::from_utf8(body).ok().map(|t| t.trim_start_matches('\u{feff}').to_string()),
    };
    read.filter(|t| !t.contains('\0')).map(File::Text).ok_or_else(|| user("error.file_type"))
}

fn page_at(body: &[u8], at: usize) -> bool {
    body[at..].strip_prefix(b"/Page").is_some_and(|rest| !rest.first().is_some_and(u8::is_ascii_alphanumeric))
}

/// A day near which this happened: the notice of readiness, else the date of the charter party, else today.
fn near(doc: &Value, id: &str) -> i64 {
    let of = |v: &Value| v.as_str().and_then(num::at).map(|t| t.div_euclid(num::DAY));
    port(doc, id).and_then(|p| of(&p["nor"])).or_else(|| doc["cp_date"].as_str().and_then(num::day_of)).unwrap_or_else(num::today)
}

/// The port of the calculation a part of the text belongs to: by name, else by kind when only one is of that kind.
fn port_for(doc: &Value, s: &Section, alone: bool, given: &str) -> Option<String> {
    let ports = list(doc, "ports");
    let id = |p: &Value| text(p, "id").to_string();
    let name = sof::bare(&s.name);
    let named: Vec<&Value> = ports.iter().filter(|p| !name.is_empty() && sof::bare(text(p, "name")) == name).collect();
    if let [one] = named[..] {
        return Some(id(one));
    }
    let of_kind: Vec<&Value> = ports.iter().filter(|p| s.kind.is_some_and(|k| p["kind"] == k)).collect();
    match of_kind[..] {
        [one] if !alone => Some(id(one)),
        _ => (alone || s.name.is_empty() && s.kind.is_none()).then(|| given.to_string()),
    }
}

/// The answer of the model, with a doubt on every line the text does not bear out.
fn checked(answer: &Value, src: &Source) -> Vec<Section> {
    let stamp = |v: &Value, key: &str| v[key].as_str().and_then(|t| num::at(t.trim()));
    let section = |p: &Value| {
        let mut found: Vec<Found> = vec![];
        for t in list(p, "times") {
            let Some(key) = TIMES.iter().find(|k| t["key"] == **k) else { continue };
            let at = stamp(t, "at");
            // Cargo work may begin before or after laytime does.
            if *key == "start" && sof::what(text(t, "quote")) == What::Kind("work") {
                continue;
            }
            let doubt = at.map_or(Some("no_date"), |at| src.doubt(text(t, "quote"), at, None));
            found.push(Found { what: Some(What::Time(key)), from: at, to: None, why: String::new(), quote: text(t, "quote").chars().take(1000).collect(), doubt });
        }
        let mut last = i64::MIN;
        for r in list(p, "records") {
            let quote = text(r, "quote");
            let what = match text(r, "kind") {
                "stop" => What::Kind("stop"),
                "delay" => What::Kind("delay"),
                "work" => What::Kind("work"),
                _ => What::Unknown,
            };
            let (from, to) = (stamp(r, "from"), stamp(r, "to"));
            let bad_end = to.is_none() && !text(r, "to").trim().is_empty();
            let doubt = match from {
                Some(from) if !bad_end => src.doubt(quote, from, to).or((from < last).then_some("order")).or((what == What::Unknown).then_some("kind")),
                _ => Some("no_date"),
            };
            last = from.unwrap_or(last).max(last);
            // A reason in other words than the text's is the model's own.
            let why = Some(text(r, "why").trim()).filter(|w| src.has(w)).map_or_else(|| sof::read(quote, 0).rest, String::from);
            found.push(Found { what: Some(what), from, to, why: why.chars().take(edit::WHY).collect(), quote: quote.chars().take(1000).collect(), doubt });
        }
        let mut s = Section { name: text(p, "name").chars().take(120).collect(), kind: None, found };
        sof::close(&mut s);
        s
    };
    list(answer, "ports").iter().map(section).filter(|s| !s.found.is_empty()).collect()
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let kept = store::load(&c, store::id_of(args)?)?;
    drop(c);
    let given = text(args, "port");
    port(&kept.doc, given).ok_or_else(|| user("error.gone"))?;
    let hint = near(&kept.doc, given);
    let file = &args["file"];
    let (words, picture) = if file.is_object() {
        let data = text(file, "data");
        if data.len() / 4 * 3 > MOST_FILE + 3 {
            return Err(user("error.limit_file"));
        }
        let body = BASE64_STANDARD.decode(data).map_err(|_| user("error.file_type"))?;
        match sniff(&body)? {
            File::Text(t) => (t, None),
            File::Picture(mime) => (String::new(), Some((body, mime))),
        }
    } else {
        (text(args, "text").to_string(), None)
    };
    if picture.is_none() && words.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if words.chars().count() > MOST_TEXT {
        return Err(user("error.too_long"));
    }
    let when = num::day_text(hint);
    let mut out = json!({ "v": kept.v, "by": "ai", "failed": false, "unreadable": false, "text": words, "ports": [] });
    let sections = if let Some((body, mime)) = picture {
        let prompt = format!("{PROMPT}\n- text: everything that is written in the document, line by line, one table row on one line. Quotes are lines of it.\nnear: {when}");
        let answer = ask::file(app, &body, mime, &prompt, &schema(true));
        let words: String = answer.as_ref().map(|a| text(a, "text").chars().take(MOST_TEXT).collect()).unwrap_or_default();
        let found = answer.map(|a| checked(&a, &Source::of(&words, hint))).unwrap_or_default();
        (out["failed"], out["unreadable"], out["text"]) = (json!(found.is_empty()), json!(found.is_empty()), json!(words));
        found
    } else {
        let asked = args["ai"] == true;
        let answer = asked.then(|| ask::text(app, PROMPT, &json!({ "near": when, "text": words }), &schema(false))).flatten();
        let found = answer.map(|a| checked(&a, &Source::of(&words, hint))).unwrap_or_default();
        if found.is_empty() {
            (out["by"], out["failed"]) = (json!("rules"), json!(asked));
            sof::rules(&words, hint)
        } else {
            found
        }
    };
    let alone = sections.len() == 1;
    let mut taken: Vec<String> = vec![];
    let ports: Vec<Value> = sections
        .iter()
        .map(|s| {
            let id = port_for(&kept.doc, s, alone, given).filter(|id| !taken.contains(id));
            taken.extend(id.clone());
            s.json(id.as_deref())
        })
        .collect();
    out["ports"] = json!(ports);
    Ok(out)
}

/// Puts the chosen lines in. Gives how many records were there already, and how many records and rows went away.
pub fn put(d: &mut Value, mode: &str, parts: &[Value]) -> Out<(usize, usize)> {
    let (mut skipped, mut lost) = (0, 0);
    // Emptied before anything goes in: two parts may be for the same port.
    if mode == "replace" {
        for (n, part) in parts.iter().enumerate() {
            let id = text(part, "port");
            if parts[..n].iter().any(|p| text(p, "port") == id) {
                continue;
            }
            let p = port_mut(d, id).ok_or_else(|| user("error.gone"))?;
            lost += list(p, "records").len() + list(p, "rows").len();
            (p["records"], p["rows"]) = (json!([]), json!([]));
        }
    }
    for part in parts {
        let id = text(part, "port");
        let was = port(d, id).ok_or_else(|| user("error.gone"))?;
        let mut new: Vec<Value> = vec![];
        let there = list(was, "records").to_vec();
        for r in list(part, "records") {
            let r = edit::record(r)?;
            let same = |x: &Value| ["kind", "from", "to"].iter().all(|k| x[*k] == r[*k]);
            if there.iter().chain(&new).any(same) { skipped += 1 } else { new.push(r) }
        }
        edit::add_records(d, id, new)?;
        let times: Vec<(String, Value)> = list(part, "times").iter().filter(|t| edit::is_time(text(t, "key")) && !t["at"].is_null()).map(|t| (format!("port/{id}/{}", text(t, "key")), t["at"].clone())).collect();
        edit::set(d, &times)?;
        // A start that is what the term gives anyway goes on following the term.
        if times.iter().any(|t| t.0.ends_with("/start")) {
            let case = doc::Case::of(d);
            let follows = case.ports.iter().find(|p| p.id == id).is_some_and(|p| p.start.is_some() && begin::auto(p).map(|a| a.0) == p.start);
            if let Some(p) = port_mut(d, id).filter(|_| follows) {
                p["start"] = Value::Null;
            }
        }
    }
    Ok((skipped, lost))
}

pub fn total(doc: &Value) -> Value {
    view::total(&calc::run(&doc::Case::of(doc)).total)
}

pub fn preview(app: &App, args: &Value) -> Rpc {
    let kept = store::load(&app.db()?, store::id_of(args)?)?;
    let mut after = kept.doc.clone();
    let (skipped, lost) = put(&mut after, text(args, "mode"), list(args, "parts"))?;
    Ok(json!({ "v": kept.v, "stale": args["v"] != kept.v, "before": total(&kept.doc), "after": total(&after), "skipped": skipped, "lost": lost }))
}
