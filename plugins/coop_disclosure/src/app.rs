//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::compare::Eval;
use crate::edit::{self, Ed};
use crate::store::{self, Kept};
use crate::view::{self, Ctx, View};
use crate::{dates, draft, file, items, others, reader, roster, rules, sample, sheet, tools};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, Wants, db};

pub struct This;

const READS: &[&str] = &["state", "rev", "widget", "judge", "file.text", "read", "roster", "draft", "reason", "sheet", "offers", "sample.load", "sample.clear", "sample.text"];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "coop_disclosure"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        static ALL: std::sync::LazyLock<Vec<&'static str>> = std::sync::LazyLock::new(|| [READS, edit::METHODS].concat());
        &ALL
    }

    fn call(&self, app: &App, method: &str, a: &Value) -> Rpc {
        match method {
            "state" => state(app, a["id"].as_i64()),
            "rev" => {
                let c = app.db()?;
                Ok(json!({ "rev": db::rev(&c)?, "today": dates::now(&c)?.0 }))
            }
            "widget" => widget(app),
            "judge" => judge(app, a),
            "file.text" => {
                let bytes = decode(a["data"].as_str().unwrap_or_default()).ok_or_else(|| user("error.file_unread"))?;
                let name = s(a, "name");
                Ok(json!({ "text": file::text(&name, &bytes)?, "name": name }))
            }
            "read" => read(app, a),
            "roster" => {
                let f = store::filing(&app.db()?, id(a))?;
                roster::read(&f.end, a["text"].as_str().unwrap_or_default(), &a["columns"], &a["kinds"])
            }
            "draft" => write_draft(app, id(a), &s(a, "what"), a["text"].as_str().unwrap_or_default()),
            "reason" => reason(app, id(a), &s(a, "item")),
            "sheet" => Ok(sheet::sheet(&app.env(), &load(app, id(a))?, a["step"].as_i64().unwrap_or(1))),
            "offers" => others::offers(app, id(a)),
            "sample.load" => change(app, sample::load),
            "sample.clear" => app.write(sample::clear),
            "sample.text" => Ok(json!({ "text": sample::text(&s(a, "side"), &dates::now(&app.db()?)?.0) })),
            _ if edit::METHODS.contains(&method) => change(app, |ed| ed.change(method, a)),
            _ => Err(not_found(method)),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::run(app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::plan(asked)
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &[tools::DATES]
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn heard(&self, app: &App, method: &str, _: &Value) -> Rpc {
        if method == "tick" {
            for (key, vars) in others::due_now(app)? {
                app.host.notify(key, vars);
            }
        }
        Ok(Value::Null)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("rev", "The screen asks it to see whether something changed."),
            ("file.text", "The assistant reads a file with its own tools and passes the text to coop_disclosure_read_document."),
            ("take", "The assistant puts in what it chose with coop_disclosure_edit_value, _edit_text, _edit_officer, _edit_record, _edit_meeting and _edit_business."),
            ("restore", "Takes back a removal right after the click on the screen."),
            ("sample.text", "Fills the box to paste into on the screen."),
        ]
    }
}

fn id(a: &Value) -> i64 {
    a["id"].as_i64().unwrap_or_default()
}

pub fn load(app: &App, id: i64) -> Out<View> {
    let c = app.db()?;
    View::load(&c, id, &dates::now(&c)?.0)
}

pub fn change(app: &App, work: impl FnOnce(&Ed) -> Rpc) -> Rpc {
    let env = app.env();
    app.write(|c| {
        let today = dates::now(c)?.0;
        work(&Ed { c, env: &env, today: &today })
    })
}

fn state(app: &App, id: Option<i64>) -> Rpc {
    let c = app.db()?;
    let today = dates::now(&c)?.0;
    let all = store::filings(&c)?;
    let mut list = vec![];
    for f in &all {
        let due = rules::due(&f.end);
        let mut row = f.json();
        row["name"] = json!(store::text(&c, f.id, "name")?.unwrap_or_default().value);
        row["left"] = json!(dates::between(&today, &due));
        row["due"] = json!(due);
        list.push(row);
    }
    // One that was removed meanwhile gives way to the usual one.
    let id = id.filter(|id| all.iter().any(|f| f.id == *id)).map_or_else(|| view::usual(&c), |id| Ok(Some(id)))?;
    let filing = match id {
        Some(id) => {
            let v = View::load(&c, id, &today)?;
            let tell = view::tell_office(&c, &v)?;
            v.json(&app.env(), tell)
        }
        None => Value::Null,
    };
    let year: i64 = today[..4].parse().unwrap_or_default();
    let hint = if today.ends_with("-12-31") { year } else { year - 1 };
    Ok(json!({ "rev": db::rev(&c)?, "today": today, "end_hint": format!("{hint}-12-31"), "filings": list, "filing": filing }))
}

fn widget(app: &App) -> Rpc {
    let c = app.db()?;
    let today = dates::now(&c)?.0;
    let mut open: Vec<_> = store::filings(&c)?.into_iter().filter(|f| !f.sample && !f.locked()).collect();
    open.sort_by_key(|f| rules::due(&f.end));
    let mut shown = None;
    for f in &open {
        let v = View::load(&c, f.id, &today)?;
        if v.judge.verdict != "no" {
            shown = Some(v);
            break;
        }
    }
    let v = match (shown, view::usual(&c)?) {
        (Some(v), _) => v,
        (None, Some(id)) => View::load(&c, id, &today)?,
        (None, None) => return Ok(json!({ "state": "none" })),
    };
    let f = &v.kept.filing;
    let state = if f.locked() { "submitted" } else if v.judge.verdict == "no" { "not_required" } else { "open" };
    Ok(json!({ "state": state, "id": f.id, "year": f.year(), "sample": f.sample, "left": v.left(), "date": v.due(), "decide": v.counts.decide, "write": v.counts.write, "submitted_on": f.submitted_on }))
}

/// Whether a cooperative of this size discloses, and until when. Keeps nothing.
pub fn judge(app: &App, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    if !items::KINDS.contains(&kind.as_str()) {
        return Err(user("error.kind"));
    }
    let end = s(a, "end");
    if dates::parse(&end).is_none() {
        return Err(user("error.date"));
    }
    let (members, capital) = (a["members"].as_i64(), a["capital"].as_i64());
    let j = rules::judge(&kind, members, capital);
    let today = dates::now(&app.db()?)?.0;
    let tell = items::is_general(&kind) && members.is_some_and(|n| n >= rules::MEMBERS_FROM);
    Ok(json!({
        "judge": { "verdict": j.verdict, "why": j.why, "missing": j.missing, "members": members, "members_from": null, "capital": capital, "approved_differs": false, "tell_office": tell },
        "due": rules::due_json(&end, &today),
    }))
}

fn ctx(k: &Kept) -> Ctx {
    let f = &k.filing;
    Ctx {
        kind: f.kind.clone(),
        start: f.start.clone(),
        end: f.end.clone(),
        purpose: k.texts.get("purpose").map(|t| t.value.clone()).unwrap_or_default(),
        types: k.tables.iter().filter(|t| t.live).map(|t| t.kind.clone()).collect(),
    }
}

/// What is in a document, beside what is kept now. Keeps nothing.
pub fn read(app: &App, a: &Value) -> Rpc {
    let k = store::kept(&app.db()?, id(a))?;
    let mut out = reader::read(app, &ctx(&k), &s(a, "side"), &s(a, "doc"), a["text"].as_str().unwrap_or_default(), a["ai"].as_bool().unwrap_or(false))?;
    // Waiting for the model may have taken a minute.
    let k = store::kept(&app.db()?, id(a))?;
    let known = view::items_of(&k);
    let Some(o) = out.as_object_mut() else { return Ok(out) };
    if let Some(rows) = o.get_mut("rows").and_then(Value::as_array_mut) {
        rows.retain(|r| r["item"] == "dividend" || known.iter().any(|i| r["item"] == i.key.as_str() && i.sides.iter().any(|x| r["side"] == *x)));
        for r in rows {
            let now = k.cells.get(&s(r, "item")).and_then(|c| c.get(&s(r, "side")));
            let unsure = r["notes"].as_array().is_some_and(|n| n.iter().any(|n| n == "sign" || n == "which"));
            r["on"] = json!(!unsure && now.is_none_or(|c| r["value"] == c.value));
            r["ver"] = json!(now.map(|c| c.ver));
            r["now"] = json!(now.map(|c| c.value));
        }
    }
    for t in o.get_mut("texts").and_then(Value::as_array_mut).into_iter().flatten() {
        let now = k.texts.get(&s(t, "key"));
        t["on"] = json!(now.is_none_or(|x| t["value"] == x.value.as_str()));
        t["ver"] = json!(now.map(|x| x.ver));
        t["now"] = json!(now.map(|x| &x.value));
    }
    Ok(out)
}

pub fn write_draft(app: &App, id: i64, what: &str, text: &str) -> Rpc {
    if !["plan", "result", "community"].contains(&what) {
        return Err(user("error.side"));
    }
    draft::write(app, &ctx(&store::kept(&app.db()?, id)?), what, text)
}

fn formula(env: &plugin_kit::Env, e: &Eval) -> String {
    let name = |k: &str| env.texts.t(&env.lang, &format!("item.{k}"), &[]);
    e.item.parts.iter().enumerate().map(|(i, (k, sign))| format!("{}{}", if *sign < 0 { " - " } else if i > 0 { " + " } else { "" }, name(k))).collect()
}

/// Which paper to look at first, and a reason to start from.
pub fn reason(app: &App, id: i64, item: &str) -> Rpc {
    let v = load(app, id)?;
    let env = app.env();
    let e = v.items.get(item).ok_or_else(|| user("error.side"))?;
    let side_name = |k: &str| env.texts.t(&env.lang, &format!("side.{k}"), &[]);
    let hints: Vec<String> = e
        .hints
        .iter()
        .map(|(how, other, side)| {
            let label = sheet::label(&env, &v, other);
            match side {
                Some(side) => format!("{how}: {label} ({})", side_name(side)),
                None => format!("{how}: {label}"),
            }
        })
        .collect();
    let sides: plugin_kit::serde_json::Map<String, Value> = e.sides.iter().map(|x| (side_name(x.side), json!(x.value))).collect();
    draft::reason(app, &json!({ "item": item, "label": sheet::label(&env, &v, item), "sides": sides, "hints": hints, "calc": formula(&env, e) }))
}

/// Base64, as the screen sends a file.
fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut held) = (0u32, 0);
    for b in text {
        let n = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(n);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    Some(out)
}

/// The filing a tool means: the one that is named, else the usual one.
pub fn meant(c: &Connection, a: &Value) -> Out<Option<i64>> {
    match a["filing"].as_i64() {
        Some(id) => Ok(Some(store::filing(c, id)?.id)),
        None => view::usual(c),
    }
}
