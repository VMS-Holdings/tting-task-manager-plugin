//! What a deck is made from: the words, the choices and the outline, before any slide is there.
use crate::check::{self, TOPIC_MAX};
use crate::cx::{Cx, arg, id};
use crate::model::*;
use crate::store::{self, Item, Plan, bad};
use crate::{edits, llm, outline, rules, slides, view};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{db, now_ms};

const OUTLINE_SECS: u64 = 120;

fn merged(d: &Draft, set: &Value) -> Out<Draft> {
    let mut whole = json!(d);
    if set.as_object().is_none_or(|o| o.keys().any(|k| whole.get(k).is_none())) {
        return Err(bad());
    }
    slides::merge(&mut whole, set);
    serde_json::from_value(whole).map_err(|_| bad())
}

pub fn lang_here(lang: &str) -> String {
    if DECK_LANGS.contains(&lang) { lang.into() } else { "en".into() }
}

/// `None` when there is nothing yet worth keeping.
pub fn save(cx: &Cx, c: &Connection, id: i64, set: &Value) -> Out<Option<Plan>> {
    if id != 0 {
        let field = set.as_object().filter(|o| o.len() == 1).and_then(|o| o.keys().next().cloned()).unwrap_or_default();
        return edits::draft(c, id, "set", &field, |p| {
            p.draft = merged(&p.draft, set)?;
            Ok(())
        })
        .map(Some);
    }
    let draft = merged(&Draft { lang: lang_here(&cx.env.lang), ..Draft::default() }, set)?;
    if draft.input.trim().is_empty() {
        return Ok(None);
    }
    let plan = Plan { draft, step: "input".into(), ..Plan::default() };
    check::plan(&plan)?;
    store::draft(c, store::add_draft(c, &plan)?).map(Some)
}

pub fn remove(c: &Connection, id: i64, back: bool) -> Out<()> {
    let at = (!back).then(now_ms);
    if c.execute("UPDATE drafts SET removed = ?2 WHERE id = ?1", params![id, at])? == 0 {
        return Err(user("error.draft_gone"));
    }
    db::bump(c)?;
    Ok(())
}

fn item_at(p: &Plan, id: i64) -> Out<usize> {
    p.items.iter().position(|i| i.id == id).ok_or_else(|| user("error.item_gone"))
}

fn new_item(text: &str) -> Item {
    Item { text: text.trim_end().into(), ..Item::default() }
}

fn place(p: &Plan, after: i64) -> usize {
    if after == 0 { 0 } else { p.items.iter().position(|i| i.id == after).map_or(p.items.len(), |n| n + 1) }
}

/// The `item.*` methods. The second is where the two texts of a merge meet, as the screen counts letters.
pub fn item(c: &Connection, op: &str, a: &Value) -> Out<(Plan, usize)> {
    let draft = id(a, "draft")?;
    let item = if op == "add" { 0 } else { id(a, "id")? };
    let mut caret = 0;
    let field = if op == "set" { format!("item.{item}") } else { String::new() };
    let plan = edits::draft(c, draft, &format!("item_{op}"), &field, |p| {
        match op {
            "add" => {
                let n = place(p, a["after"].as_i64().unwrap_or(0));
                p.items.insert(n, new_item(a["text"].as_str().unwrap_or_default()));
            }
            "set" => {
                let n = item_at(p, item)?;
                if a["force"] != true && a["seen"].as_i64().is_some_and(|seen| p.items[n].rev > seen) {
                    return Err(user("error.changed_elsewhere"));
                }
                p.items[n].text = arg::<String>(a, "text")?;
                p.items[n].layout.clear();
            }
            "split" => {
                let n = item_at(p, item)?;
                let texts: Vec<String> = arg(a, "texts")?;
                let (first, rest) = texts.split_first().ok_or_else(bad)?;
                p.items[n].text = first.clone();
                p.items.splice(n + 1..n + 1, rest.iter().map(|t| new_item(t)));
            }
            "merge" => {
                let n = item_at(p, item)?;
                if n == 0 {
                    return Err(user("error.no_item_above"));
                }
                let from = p.items.remove(n).text;
                let to = &mut p.items[n - 1].text;
                if !to.trim().is_empty() && !from.trim().is_empty() {
                    to.push('\n');
                }
                caret = to.encode_utf16().count();
                to.push_str(&from);
            }
            "move" => {
                let n = item_at(p, item)?;
                let after = a["after"].as_i64().unwrap_or(0);
                if after != item {
                    let i = p.items.remove(n);
                    let n = place(p, after);
                    p.items.insert(n, i);
                }
            }
            "delete" => {
                let n = item_at(p, item)?;
                p.items.remove(n);
                if p.items.is_empty() {
                    p.items.push(Item::default());
                }
            }
            _ => return Err(bad()),
        }
        if p.step == "input" {
            p.step = "outline".into();
        }
        Ok(())
    })?;
    Ok((plan, caret))
}

fn put_items(p: &mut Plan, texts: Vec<String>) {
    p.items = texts.into_iter().map(|t| new_item(&t)).collect();
    p.step = "outline".into();
}

pub fn set_outline(c: &Connection, draft: i64, texts: Vec<String>) -> Out<Plan> {
    edits::draft(c, draft, "outline", "", |p| {
        put_items(p, texts);
        Ok(())
    })
}

/// The outline without a model: a frame to fill in for a topic, the parts of the text for a text.
pub fn by_rules(cx: &Cx, d: &Draft) -> Vec<String> {
    if d.way == "topic" {
        return outline::frame(&cx.env.texts, &d.lang, &d.input, d.count.into());
    }
    let parts = if d.split == "mine" { rules::split_marks(&d.input) } else { rules::split_plain(&d.input, Some(d.count.into())) };
    outline::fit_items(parts)
}

fn ready(d: &Draft) -> Out<()> {
    if d.input.trim().is_empty() {
        return Err(user(if d.way == "topic" { "error.topic_empty" } else { "error.text_empty" }));
    }
    if d.way == "topic" && check::longer(d.input.trim(), TOPIC_MAX) {
        return Err(user("error.topic_long"));
    }
    if d.way != "topic" && d.split == "mine" && rules::split_marks(&d.input).is_empty() {
        return Err(user("error.text_empty"));
    }
    Ok(())
}

pub fn needs_model(d: &Draft) -> bool {
    d.way == "topic" || d.handling != "keep"
}

/// Starts the outline, or gives it at once when no model has to write it.
pub fn start_outline(app: &App, cx: &Cx, draft: i64, ai: bool) -> Rpc {
    let plan = store::draft(&app.db()?, draft)?;
    ready(&plan.draft)?;
    let key = format!("outline:{draft}");
    if cx.state.jobs.busy(&key) {
        return Err(user("error.busy"));
    }
    if !ai || !needs_model(&plan.draft) {
        let texts = by_rules(cx, &plan.draft);
        return app.write(|c| {
            let p = set_outline(c, draft, texts)?;
            Ok(json!({ "draft": view::draft(cx, c, &p)? }))
        });
    }
    let total = plan.draft.count.into();
    let job = crate::jobs::start(cx, Some(app), &key, total, move |app, cx, job| {
        let d = &plan.draft;
        let line = llm::Line::new(app, cx, job);
        let answer = write_outline(&line, d);
        let (texts, error) = match answer {
            Ok(texts) => (texts, None),
            Err(llm::Fail::Stopped) => return Ok(Value::Null.into()),
            Err(llm::Fail::NoModel) => (by_rules(cx, d), Some("error.outline_no_model")),
            Err(llm::Fail::Failed) => (by_rules(cx, d), Some("error.outline_failed")),
        };
        store::write(app, |c| {
            if job.stopped() {
                return Ok(());
            }
            set_outline(c, draft, texts).map(|_| ())
        })?;
        if let Some(error) = error {
            return Err(user(error));
        }
        job.step(d.count.into());
        let vars = json!({ "title": store::draft_name(d, "") });
        Ok(crate::jobs::End { result: json!({ "draft": draft }), notice: Some(("notice.outlined", vars)) })
    })?;
    Ok(json!({ "job": job.json() }))
}

fn write_outline(line: &llm::Line, d: &Draft) -> Result<Vec<String>, llm::Fail> {
    let parts = if d.way != "topic" && d.split == "mine" { rules::split_marks(&d.input) } else { vec![] };
    let count = if parts.is_empty() { usize::from(d.count) } else { parts.len().min(rules::COUNT_MAX) };
    let mut input = json!({ "count": count, "language": llm::language(&d.lang), "tone": d.tone, "audience": d.audience, "instructions": d.extra });
    let system = if d.way == "topic" {
        input["topic"] = json!(d.input.trim());
        llm::prompts::OUTLINE_TOPIC.to_string()
    } else {
        if parts.is_empty() { input["text"] = json!(d.input) } else { input["parts"] = json!(parts[..count]) }
        llm::prompts::outline_text(d.handling == "shorten", !parts.is_empty())
    };
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["slides"], "properties": { "slides": { "type": "array", "maxItems": count, "items": {
        "type": "object", "additionalProperties": false, "required": ["title", "points"],
        "properties": { "title": { "type": "string" }, "points": { "type": "array", "maxItems": 8, "items": { "type": "string" } } } } } } });
    let mut texts = line.ask(&system, &input, &schema, OUTLINE_SECS, |v| {
        let all: Vec<String> = v["slides"]
            .as_array()?
            .iter()
            .take(count)
            .filter_map(|s| {
                let points: Vec<String> = s["points"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                let text = outline::item_text(s["title"].as_str().unwrap_or_default(), &points);
                text.contains(char::is_alphanumeric).then_some(text)
            })
            .collect();
        (!all.is_empty()).then_some(all)
    })?;
    // One slide for each part the person cut: what the model left out stays as it was written.
    texts.extend(parts.iter().skip(texts.len()).cloned());
    Ok(outline::fit_items(texts))
}
