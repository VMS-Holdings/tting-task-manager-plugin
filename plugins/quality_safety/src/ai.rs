//! What the model writes down before a person does. Everything here is a suggestion: nothing is saved, and without the model plain
//! rules answer. Scores, verdicts and states never come from here.
mod ask;
mod form;
#[cfg(test)]
mod tests;

use crate::app;
use crate::clock;
use crate::export::{self, said};
use crate::sheet::{self, fold};
use crate::store::{self, Cx, TEXT_MAX, TITLE_MAX};
use crate::{times, words};
use ask::Source;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashMap;

const SOURCE_MAX: usize = 60_000;
/// Open actions the model compares with.
const OPEN: usize = 80;

pub fn call(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "ai.checklist" => checklist(app, args),
        "ai.answers" => answers(app, args),
        "ai.actions" => actions(app, args),
        "ai.summary" => summary(app, args),
        "ai.risks" => risks(app, args),
        "ai.job" => job(app, args),
        "ai.permit" => permit(app, args),
        "ai.meeting" => meeting(app, args),
        "ai.columns" => columns(app, args),
        _ => Err(not_found(method)),
    }
}

// ---------- what is given, and what may come back ----------

/// Reads what a question needs. The storage is closed again before the model is asked.
fn given<T>(app: &App, read: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
    let env = app.env();
    let mut out = None;
    app.write(|c| {
        out = Some(read(&app::cx(c, &env, "")?)?);
        Ok(Value::Null)
    })?;
    out.ok_or_else(|| user("error.failed"))
}

fn wanted(args: &Value, max: usize) -> Out<String> {
    let text = s(args, "text");
    if text.is_empty() {
        Err(user("error.nothing"))
    } else if text.chars().count() > max {
        Err(user("error.too_long"))
    } else {
        Ok(text)
    }
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn cut(v: &Value, max: usize) -> String {
    v.as_str().unwrap_or_default().trim().chars().take(max).collect()
}

fn figures(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.')).map(|x| x.trim_matches('.').to_string()).filter(|x| !x.is_empty()).collect()
}

/// True when every number of the words was given.
fn holds(words: &str, given: &str) -> bool {
    let known = figures(given);
    figures(words).iter().all(|n| known.contains(n))
}

/// The words are somewhere in the text, whatever the spaces and signs between them.
fn within(text: &str, words: &str) -> bool {
    let plain = |x: &str| x.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let words = plain(words);
    !words.is_empty() && plain(text).contains(&words)
}

fn lines(v: &Value, given: &str, most: usize) -> String {
    let line = |l: &Value| cut(l, 300).replace('\n', " ");
    list(v).map(line).filter(|l| !l.is_empty() && holds(l, given)).take(most).collect::<Vec<_>>().join("\n")
}

fn titles(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|r| s(r, "title")).collect()
}

fn rows_of(cx: &Cx, kind: &str, f: Value) -> Out<Vec<Value>> {
    Ok(app::with(cx, "list", &json!({ "kind": kind, "f": f, "limit": 5000 }))?["rows"].as_array().cloned().unwrap_or_default())
}

/// The one of the known names that is in the text, the longest first.
fn named(text: &str, names: &[String]) -> Option<String> {
    let low = fold(text);
    names.iter().filter(|n| !n.trim().is_empty() && low.contains(&fold(n))).max_by_key(|n| n.chars().count()).cloned()
}

/// What the model says about a place or machine: one of the known names, or as it was written.
fn grounded(v: &Value, text: &str, known: &[String]) -> Option<String> {
    let v = cut(v, TITLE_MAX);
    known.iter().find(|k| !v.is_empty() && fold(k) == fold(&v)).cloned().or_else(|| within(text, &v).then_some(v))
}

/// Names used in records so far, such as places.
fn used(cx: &Cx, key: &str) -> Out<Vec<String>> {
    let all = ["inspection", "risk", "job", "permit", "action"].iter().map(|k| store::all(cx.c, k)).collect::<Out<Vec<_>>>()?.concat();
    Ok(store::used(all.iter().map(|r| r.text(key).to_string())))
}

// ---------- checklists ----------

fn mime(bytes: &[u8]) -> Option<&'static str> {
    Some(match bytes {
        [b'%', b'P', b'D', b'F', ..] => "application/pdf",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return None,
    })
}

fn checklist(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let words = |key: &str| env.texts.t(&env.lang, key, &[]);
    let file = args["file"].is_object().then(|| store::decode(args["file"]["data"].as_str().unwrap_or_default())).transpose()?;
    let name = s(&args["file"], "name");
    let name = name.rsplit_once('.').map_or(name.as_str(), |x| x.0).trim().to_string();
    let from_file = |bytes: &[u8]| -> Out<String> {
        let rows = sheet::table_of(bytes, &env.lang)?.rows;
        Ok(rows.iter().map(|r| r.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join("\t")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"))
    };
    let seen = file.as_deref().and_then(|b| Some((b, mime(b)?)));
    let text = match (&file, seen) {
        (_, Some(_)) => String::new(),
        (Some(bytes), None) => from_file(bytes)?.chars().take(SOURCE_MAX).collect(),
        (None, None) => wanted(args, SOURCE_MAX)?,
    };
    let source = seen.map_or(Source::Words(&text), |(b, mime)| Source::File(b, mime));
    let made = ask::checklist(app, &source).and_then(|v| Some((cut(&v["title"], TITLE_MAX), form::of_model(&v, &words)?)));
    let (by, title, (form, cut)) = match made {
        Some((title, form)) => ("model", title, form),
        None if seen.is_some() => return Err(user("error.unread")),
        None => ("rules", String::new(), form::of_lines(&text, &words).ok_or_else(|| user("error.unread"))?),
    };
    let form = crate::form::check(&form)?.map_err(|_| user("error.unread"))?;
    let title = [title, name].into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| words("rules.checklist"));
    Ok(json!({ "by": by, "title": title, "form": form, "cut": cut }))
}

// ---------- inspections ----------

fn inspection(cx: &Cx, args: &Value) -> Rpc {
    app::with(cx, "get", &json!({ "kind": "inspection", "id": args["id"] }))
}

fn answers(app: &App, args: &Value) -> Rpc {
    let text = wanted(args, TEXT_MAX)?;
    let (rec, shown) = given(app, |cx| {
        let rec = inspection(cx, args)?;
        let shown: HashMap<String, String> = export::questions(&rec).iter().map(|q| s(q.item, "id")).map(|id| (id.clone(), said_now(cx, &rec, &id))).collect();
        Ok((rec, shown))
    })?;
    // Signatures, photos, measurements and days are only entered by the person who was there.
    let items: Vec<Value> = export::questions(&rec).iter().map(|q| q.item.clone()).filter(|i| ["choice", "multi", "check", "text", "number", "slider"].contains(&i["type"].as_str().unwrap_or_default())).collect();
    let input = json!({ "words": text, "questions": items.iter().map(|i| json!({ "id": i["id"], "ask": i["ask"], "type": i["type"],
        "options": list(&i["options"]).map(|o| json!({ "id": o["id"], "text": o["text"], "problem": o["flag"] })).collect::<Vec<_>>(), "answer_now": shown.get(&s(i, "id")) })).collect::<Vec<_>>() });
    let Some(v) = ask::answers(app, &input) else {
        return Ok(json!({ "by": "rules", "rows": [], "left": text }));
    };
    let mut rows: Vec<Value> = vec![];
    for r in list(&v["rows"]) {
        let Some(item) = items.iter().find(|i| i["id"] == r["item"]) else { continue };
        if rows.iter().any(|x| x["item"] == r["item"]) {
            continue;
        }
        let from = cut(&r["from"], 500);
        if !within(&text, &from) || r["rest"] == true && !words::speaks_of_the_rest(&from) {
            continue;
        }
        let Some((value, words)) = answer(app, item, r, &text) else { continue };
        let note = cut(&r["note"], TEXT_MAX);
        rows.push(json!({ "item": item["id"], "ask": item["ask"], "value": value, "shown": words, "from": from,
            "note": if r["rest"] != true && holds(&note, &text) { note } else { String::new() },
            "answered": !rec["answers"][s(item, "id")]["value"].is_null() }));
    }
    let heard: Vec<String> = rows.iter().map(|r| s(r, "from")).collect();
    let mut left = unheard(&text, &heard);
    // The model may say of words it also used that they belong nowhere.
    let more = cut(&v["left"], TEXT_MAX);
    let more: Vec<&str> = more.lines().map(str::trim).filter(|l| within(&text, l) && !within(&left.join("\n"), l)).collect();
    left.extend(more.into_iter().map(String::from));
    Ok(json!({ "by": "model", "rows": rows, "left": cut(&json!(left.join("\n")), TEXT_MAX) }))
}

/// Words that only join two others.
const JOINING: &[&str] = &["그리고", "그런데", "근데", "그래서", "하지만", "and", "but", "also", "then", "y", "pero", "et", "mais", "puis", "e", "mas", "それから", "そして", "また", "还有", "而且", "但是", "另外"];

/// The parts of the text that nothing in `heard` was taken from.
fn unheard(text: &str, heard: &[String]) -> Vec<String> {
    let all: Vec<char> = text.chars().collect();
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let letters: Vec<(usize, char)> = all.iter().enumerate().filter(|(_, c)| c.is_alphanumeric()).map(|(i, c)| (i, low(*c))).collect();
    let mut used = vec![false; all.len()];
    for words in heard {
        let words: Vec<char> = words.chars().filter(|c| c.is_alphanumeric()).map(low).collect();
        let hits = |i: usize| !words.is_empty() && letters[i..].len() >= words.len() && letters[i..].iter().zip(&words).all(|(a, b)| a.1 == *b);
        let places: Vec<usize> = (0..letters.len()).filter(|i| hits(*i)).collect();
        if let Some(at) = places.iter().find(|i| !used[letters[**i].0]).or(places.first()) {
            used[letters[*at].0..=letters[at + words.len() - 1].0].fill(true);
        }
    }
    let ends = |i: usize| match all[i] {
        '\n' | '。' | '、' | '，' | '；' | '！' | '？' => true,
        '.' | ',' | ';' | '!' | '?' => all.get(i + 1).is_none_or(|c| c.is_whitespace()),
        _ => false,
    };
    let mut out = vec![];
    let mut from = 0;
    for to in (0..=all.len()).filter(|i| *i == all.len() || ends(*i)) {
        let mut i = from;
        while i < to {
            let end = (i..to).find(|n| used[*n]).unwrap_or(to);
            let (mut a, mut b) = (i, end);
            // `낮고` of which `낮` was taken leaves no word behind. Languages without spaces have no such pieces.
            let piece = |c: char| c.is_alphanumeric() && ((c as u32) < 0x2e80 || ('가'..='힣').contains(&c));
            if a > from && piece(all[a - 1]) {
                a += all[a..b].iter().take_while(|c| piece(**c)).count();
            }
            if b < to && piece(all[b]) {
                b -= all[a..b].iter().rev().take_while(|c| piece(**c)).count();
            }
            let words: String = all[a..b].iter().collect();
            let words = words.trim_matches(|c: char| !c.is_alphanumeric() && !"()[]\"'“”‘’%°".contains(c));
            if words.chars().filter(|c| c.is_alphanumeric()).count() > 1 && !words.split_whitespace().all(|w| JOINING.contains(&w.to_lowercase().as_str())) {
                out.push(words.to_string());
            }
            i = (end..to).find(|n| !used[*n]).unwrap_or(to);
        }
        from = to + 1;
    }
    out
}

/// The value for `inspection.answer` and its words, when the answer fits the question.
fn answer(app: &App, item: &Value, r: &Value, text: &str) -> Option<(Value, String)> {
    let chosen: Vec<&Value> = list(&item["options"]).filter(|o| list(&r["option"]).any(|id| *id == o["id"])).collect();
    let rest = r["rest"] == true;
    let words = chosen.iter().map(|o| s(o, "text")).collect::<Vec<_>>().join(", ");
    match item["type"].as_str()? {
        // Whoever says that the rest is fine did not report a problem.
        "choice" => (chosen.len() == 1 && !(rest && chosen[0]["flag"] == true)).then(|| (chosen[0]["id"].clone(), words)),
        "multi" => (!chosen.is_empty() && !rest).then(|| (chosen.iter().map(|o| o["id"].clone()).collect(), words)),
        "check" => (r["ticked"] == true).then(|| (json!(true), app.t("common.yes", &[]))),
        "text" => Some(cut(&r["text"], TEXT_MAX)).filter(|t| !rest && !t.is_empty() && holds(t, text)).map(|t| (json!(t), t)),
        _ => {
            let n = cut(&r["text"], 40);
            let value: f64 = n.parse().ok()?;
            let range = &item["range"];
            let fits = range["min"].as_f64().is_none_or(|m| value >= m) && range["max"].as_f64().is_none_or(|m| value <= m);
            (!rest && fits && holds(&n, text)).then(|| (json!(value), export::num(&json!(value))))
        }
    }
}

/// The flagged answers as the rules see them: `{item, ask, answer, note, title, type, priority}`.
fn problems(cx: &Cx, rec: &Value) -> Vec<Value> {
    let all = export::questions(rec);
    let one = |q: &export::Asked| {
        let id = s(q.item, "id");
        let (a, m) = (&rec["answers"][&id], &rec["measured"][&id]);
        let (ask, note) = (s(q.item, "ask"), s(a, "note"));
        let measured = q.item["type"] == "measure";
        let first = note.lines().next().unwrap_or_default();
        let title = if first.is_empty() { ask.clone() } else { first.to_string() };
        json!({ "item": id, "ask": ask, "answer": said(cx, q.item, a, m), "note": note, "title": title.chars().take(TITLE_MAX).collect::<String>(), "description": note,
            "type": if measured { "nonconformity" } else { "corrective" }, "priority": if m["verdict"] == "critical" { "high" } else { "medium" } })
    };
    all.iter().filter(|q| list(&rec["flagged"]).any(|f| *f == q.item["id"])).map(one).collect()
}

fn open_actions(cx: &Cx, sample: &Value) -> Out<Vec<Value>> {
    let open = rows_of(cx, "action", json!({}))?;
    Ok(open.into_iter().filter(|a| (a["status"] == "todo" || a["status"] == "doing") && a["sample"] == *sample).take(OPEN).collect())
}

fn actions(app: &App, args: &Value) -> Rpc {
    let (rec, drafts, open) = given(app, |cx| {
        let rec = inspection(cx, args)?;
        let (drafts, open) = (problems(cx, &rec), open_actions(cx, &rec["sample"])?);
        Ok((rec, drafts, open))
    })?;
    if drafts.is_empty() {
        return Ok(json!({ "by": "rules", "rows": [] }));
    }
    let brief = |a: &Value| json!({ "id": a["id"], "no": a["no"], "title": a["title"], "place": a["place"] });
    let same = |a: &Value| json!({ "id": a["id"], "no": a["no"], "title": a["title"] });
    let problem = |d: &Value| json!({ "item": d["item"], "question": d["ask"], "answer": d["answer"], "note": d["note"] });
    let input = json!({ "inspection": rec["title"], "place": rec["place"], "problems": drafts.iter().map(problem).collect::<Vec<_>>(), "open": open.iter().map(brief).collect::<Vec<_>>() });
    let heard = ask::actions(app, &input);
    let facts = input.to_string();
    let mut by = "rules";
    let rows: Vec<Value> = drafts
        .iter()
        .map(|d| {
            let mut out = json!({ "item": d["item"], "title": d["title"], "description": d["description"], "type": d["type"], "priority": d["priority"],
                "same": open.iter().find(|a| fold(&s(a, "title")) == fold(&s(d, "title"))).map(same) });
            let Some(r) = heard.as_ref().and_then(|v| list(&v["rows"]).find(|r| r["item"] == d["item"])) else { return out };
            let title = cut(&r["title"], TITLE_MAX);
            if title.is_empty() || !holds(&title, &facts) {
                return out;
            }
            by = "model";
            out["title"] = json!(title);
            let more = cut(&r["description"], TEXT_MAX);
            if holds(&more, &facts) {
                out["description"] = json!(more);
            }
            if ["corrective", "nonconformity", "work", "maintenance", "repair"].iter().any(|t| r["type"] == *t) {
                out["type"] = r["type"].clone();
            }
            // A critical value stays urgent, whatever the model thinks.
            if d["priority"] != "high" && ["low", "medium", "high"].iter().any(|p| r["priority"] == *p) {
                out["priority"] = r["priority"].clone();
            }
            if let Some(a) = open.iter().find(|a| a["id"].is_i64() && a["id"] == r["same"]) {
                out["same"] = same(a);
            }
            out
        })
        .collect();
    Ok(json!({ "by": by, "rows": rows }))
}

fn said_now(cx: &Cx, rec: &Value, id: &str) -> String {
    let all = export::questions(rec);
    all.iter().find(|q| q.item["id"] == id).map(|q| said(cx, q.item, &rec["answers"][id], &rec["measured"][id])).unwrap_or_default()
}

fn summary(app: &App, args: &Value) -> Rpc {
    let (input, rules) = given(app, |cx| {
        let rec = inspection(cx, args)?;
        let bad = problems(cx, &rec);
        let open: Vec<&Value> = list(&rec["actions"]).filter(|a| a["status"] == "todo" || a["status"] == "doing").collect();
        let score = match rec["score"]["pct"].as_f64() {
            Some(_) => cx.t("rules.score", &[("score", format!("{} / {} ({}%)", export::num(&rec["score"]["got"]), export::num(&rec["score"]["max"]), export::num(&rec["score"]["pct"])))]),
            None => cx.t("rules.no_score", &[]),
        };
        let count = if bad.is_empty() { cx.t("rules.no_flags", &[]) } else { cx.t("rules.flags", &[("n", bad.len().to_string())]) + ": " + &bad.iter().map(|b| s(b, "ask")).collect::<Vec<_>>().join(", ") };
        let todo = if open.is_empty() { cx.t("rules.no_actions", &[]) } else { cx.t("rules.open_actions", &[("n", open.len().to_string())]) + ": " + &open.iter().map(|a| s(a, "title")).collect::<Vec<_>>().join(", ") };
        let answered: Vec<Value> = export::questions(&rec)
            .iter()
            .filter(|q| q.item["type"] != "signature")
            .map(|q| (q, said_now(cx, &rec, &s(q.item, "id"))))
            .filter(|(_, a)| !a.is_empty())
            .map(|(q, a)| json!({ "question": q.item["ask"], "answer": a, "note": rec["answers"][s(q.item, "id")]["note"], "problem": bad.iter().any(|b| b["item"] == q.item["id"]) }))
            .collect();
        let actions: Vec<Value> = list(&rec["actions"]).map(|a| json!({ "title": a["title"], "due": a["due"], "status": a["status"] })).collect();
        let input = json!({ "inspection": rec["title"], "place": rec["place"], "score": rec["score"], "problems": bad.len(), "answers": answered, "actions": actions });
        Ok((input, json!({ "bad": format!("{score}\n{count}"), "todo": todo, "next": "" })))
    })?;
    let facts = input.to_string();
    let made = ask::summary(app, &input).map(|v| json!({ "bad": lines(&v["bad"], &facts, 3), "todo": lines(&v["todo"], &facts, 3), "next": lines(&v["next"], &facts, 3) }));
    let made = made.filter(|m| ["bad", "todo", "next"].iter().any(|k| m[*k] != ""));
    Ok(json!({ "by": if made.is_some() { "model" } else { "rules" }, "summary": made.unwrap_or(rules) }))
}

// ---------- risks ----------

fn score(v: &Value) -> Value {
    if v.as_i64().is_some_and(|n| (1..=5).contains(&n)) { v.clone() } else { Value::Null }
}

fn controls(v: &Value) -> Vec<Value> {
    let one = |c: &Value| {
        let name = cut(&c["name"], TITLE_MAX);
        let kind = ["remove", "replace", "isolate", "engineer", "admin", "ppe"].into_iter().find(|t| c["type"] == *t).unwrap_or("admin");
        (!name.is_empty()).then(|| json!({ "name": name, "type": kind }))
    };
    list(v).filter_map(one).take(6).collect()
}

/// Parts of words that two texts can share: beginnings of words, and pairs of letters where words are not cut by spaces.
fn stems(text: &str) -> Vec<String> {
    let mut out = vec![];
    for w in text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let letters: Vec<char> = w.chars().collect();
        if w.is_ascii() || (letters[0] as u32) < 0x1100 {
            if letters.len() >= 4 {
                out.push(letters[..letters.len().min(5)].iter().collect());
            }
        } else {
            out.extend(letters.windows(2).map(|p| p.iter().collect::<String>()));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The risks of the packs that share a telling word with the text, the closest first.
fn from_packs(text: &str, packs: &Value) -> Vec<Value> {
    let all: Vec<&Value> = list(&packs["rows"]).flat_map(|p| list(&p["risks"])).collect();
    let words = |r: &Value| [s(r, "title"), s(r, "hazard"), s(r, "category")].join(" ");
    let each: Vec<Vec<String>> = all.iter().map(|r| stems(&words(r))).collect();
    let kinds: Vec<&str> = words::dangers(text).into_iter().map(|d| d.0).collect();
    // What stands in many of them, such as "work", says nothing.
    let telling: Vec<String> = stems(text).into_iter().filter(|x| (1..=4).contains(&each.iter().filter(|e| e.contains(x)).count())).collect();
    let mut hits: Vec<(usize, &Value)> = all
        .iter()
        .zip(&each)
        .map(|(r, e)| (telling.iter().filter(|x| e.contains(x)).count() + 2 * words::dangers(&words(r)).iter().filter(|d| kinds.contains(&d.0)).count(), *r))
        .filter(|h| h.0 > 0)
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.into_iter().take(10).map(|h| h.1.clone()).collect()
}

fn risks(app: &App, args: &Value) -> Rpc {
    let text = wanted(args, TEXT_MAX)?;
    let (known, categories, packs) = given(app, |cx| {
        let known: Vec<Value> = rows_of(cx, "risk", json!({ "register": args["register"] }))?.into_iter().filter(|r| r["status"] != "archived").collect();
        Ok((titles(&known), used(cx, "category")?, app::with(cx, "packs", &json!({}))?))
    })?;
    let heard = ask::risks(app, &json!({ "words": text, "known": known, "categories": categories }));
    let is_known = |title: &str| known.iter().find(|k| fold(k) == fold(title)).cloned();
    let mut already: Vec<String> = heard.iter().flat_map(|v| list(&v["already"])).filter_map(|t| is_known(t.as_str()?)).collect();
    let read = |r: &Value, already: &mut Vec<String>| {
        let title = cut(&r["title"], TITLE_MAX);
        if let Some(k) = is_known(&title) {
            already.push(k);
            return None;
        }
        (!title.is_empty() && holds(&title, &text)).then(|| {
            json!({ "title": title, "hazard": cut(&r["hazard"], TITLE_MAX), "category": cut(&r["category"], TITLE_MAX), "likelihood": score(&r["likelihood"]), "severity": score(&r["severity"]),
                "why": cut(&r["why"], 300), "controls": controls(&r["controls"]) })
        })
    };
    let made: Vec<Value> = heard.iter().flat_map(|v| list(&v["rows"])).filter_map(|r| read(r, &mut already)).take(10).collect();
    let by = if made.is_empty() && already.is_empty() { "rules" } else { "model" };
    let rows = if by == "model" { made } else { from_packs(&text, &packs).iter().filter_map(|r| read(&with_plain_title(r), &mut already)).collect() };
    let mut seen: Vec<String> = vec![];
    already.retain(|k| !seen.contains(k) && { seen.push(k.clone()); true });
    Ok(json!({ "by": by, "rows": rows, "known": already }))
}

/// Why a pack thinks so is not written anywhere.
fn with_plain_title(r: &Value) -> Value {
    let mut out = r.clone();
    out["why"] = json!("");
    out
}

// ---------- jobs ----------

fn job(app: &App, args: &Value) -> Rpc {
    let text = wanted(args, TEXT_MAX)?;
    let (places, machines, risks) = given(app, |cx| Ok((used(cx, "place")?, used(cx, "equipment")?, rows_of(cx, "risk", json!({ "tab": "open" }))?)))?;
    let risks: Vec<Value> = risks.iter().filter(|r| r["status"] == "open").map(|r| json!({ "id": r["id"], "title": r["title"], "place": r["place"] })).collect();
    let heard = ask::job(app, &json!({ "words": text, "places": places, "equipment": machines, "risks": risks }));
    let by = if heard.is_some() { "model" } else { "rules" };
    let v = heard.unwrap_or_default();
    // The words that always mean danger count with or without the model.
    let mut found: Vec<(&str, String)> = words::dangers(&text);
    for h in list(&v["hazards"]) {
        let word = cut(&h["word"], 60);
        if let Some(kind) = words::KINDS.into_iter().find(|k| h["kind"] == *k).filter(|k| within(&text, &word) && !found.iter().any(|f| f.0 == *k)) {
            found.push((kind, word));
        }
    }
    let hazards: Vec<&str> = words::KINDS.into_iter().filter(|k| found.iter().any(|f| f.0 == *k)).collect();
    let first = text.lines().next().unwrap_or_default();
    let title = Some(cut(&v["title"], TITLE_MAX)).filter(|t| !t.is_empty() && holds(t, &text)).unwrap_or_else(|| first.chars().take(TITLE_MAX).collect());
    let place = grounded(&v["place"], &text, &places).or_else(|| named(&text, &places)).unwrap_or_default();
    let machine = grounded(&v["equipment"], &text, &machines).or_else(|| named(&text, &machines)).unwrap_or_default();
    let picked: Vec<&Value> = risks.iter().map(|r| &r["id"]).filter(|id| list(&v["risks"]).any(|x| x == *id)).collect();
    let step = |(i, t): (usize, &Value)| {
        let title = cut(&t["title"], TITLE_MAX);
        let controls: Vec<String> = list(&t["controls"]).map(|c| cut(c, TITLE_MAX)).filter(|c| !c.is_empty()).take(6).collect();
        let permits: Vec<&str> = hazards.iter().copied().filter(|k| list(&t["permits"]).any(|p| p == *k)).collect();
        (!title.is_empty()).then(|| json!({ "id": format!("t{}", i + 1), "title": title, "hazard": cut(&t["hazard"], TITLE_MAX), "controls": controls, "permits": permits, "hold": t["hold"] == true, "released": null }))
    };
    let steps: Vec<Value> = list(&v["steps"]).enumerate().filter_map(step).take(8).collect();
    let lessons = given(app, |cx| app::with(cx, "job.lessons", &json!({ "title": title, "place": place, "hazards": hazards })))?;
    let words: Map<String, Value> = found.into_iter().map(|(k, w)| (k.to_string(), json!(w))).collect();
    Ok(json!({ "by": by, "set": { "title": title, "place": place, "equipment": machine, "hazards": hazards, "risks": picked }, "words": words, "steps": steps, "lessons": lessons["rows"] }))
}

// ---------- permits ----------

fn permit(app: &App, args: &Value) -> Rpc {
    let text = wanted(args, TEXT_MAX)?;
    let (people, zones, machines, types, now) = given(app, |cx| {
        let people: Vec<Value> = store::all(cx.c, "person")?.iter().filter(|p| p.data["hidden"] != true).map(|p| json!({ "id": p.id, "name": p.title })).collect();
        Ok((people, used(cx, "zone")?, used(cx, "equipment")?, crate::permits::types(cx)?, cx.now))
    })?;
    let heard = ask::permit(app, &json!({ "words": text, "zones": zones }));
    let by = if heard.is_some() { "model" } else { "rules" };
    let v = heard.unwrap_or_default();
    let mut set = Map::new();
    let mut unsure: Vec<&str> = vec![];
    let mut put = |key: &'static str, value: Option<Value>| match value {
        Some(v) => drop(set.insert(key.into(), v)),
        None => {
            if ["type", "title", "zone", "start", "end", "holder"].contains(&key) {
                unsure.push(key);
            }
        }
    };
    let kind = words::KINDS.into_iter().find(|k| v["type"] == *k);
    put("type", kind.map(|k| json!(k)));
    put("title", Some(cut(&v["title"], TITLE_MAX)).filter(|t| !t.is_empty() && holds(t, &text)).map(|t| json!(t)));
    put("description", Some(cut(&v["description"], TEXT_MAX)).filter(|t| !t.is_empty() && holds(t, &text)).map(|t| json!(t)));
    put("zone", grounded(&v["zone"], &text, &zones).filter(|z| within(&text, z)).or_else(|| named(&text, &zones)).map(|z| json!(z)));
    put("place", Some(cut(&v["place"], TITLE_MAX)).filter(|p| within(&text, p)).map(|p| json!(p)));
    put("equipment", grounded(&v["equipment"], &text, &machines).filter(|m| within(&text, m)).or_else(|| named(&text, &machines)).map(|m| json!(m)));
    let names: Vec<String> = people.iter().map(|p| s(p, "name")).collect();
    let holder = cut(&v["holder"], 80);
    let name = names.iter().find(|n| fold(n) == fold(&holder) && within(&text, n)).cloned().or_else(|| within(&text, &holder).then(|| holder.clone())).or_else(|| named(&text, &names));
    put("holder", name.map(|n| people.iter().find(|p| fold(&s(p, "name")) == fold(&n)).cloned().unwrap_or_else(|| json!({ "name": n }))));
    let max = kind.and_then(|k| types[k]["max"].as_i64());
    // Without a kind, only what no kind allows is too long.
    let most = max.or_else(|| words::KINDS.iter().filter_map(|k| types[*k]["max"].as_i64()).max()).unwrap_or(24);
    let when = times::when(&text, now, &app.env().lang, max.unwrap_or(4).clamp(1, 4), most);
    put("start", when.start.map(|t| json!(t.format("%Y-%m-%dT%H:%M").to_string())));
    put("end", when.end.map(|t| json!(t.format("%H:%M").to_string())));
    if !when.sure {
        unsure.extend(["start", "end"].iter().filter(|k| !unsure.contains(k)).copied().collect::<Vec<_>>());
    }
    Ok(json!({ "by": by, "set": set, "unsure": unsure, "over": when.over.then_some(most) }))
}

// ---------- meetings ----------

fn meeting(app: &App, args: &Value) -> Rpc {
    let (input, topic, notes, ids) = given(app, |cx| {
        let day = args["day"].as_str().and_then(clock::date).unwrap_or_else(|| cx.today());
        let on = clock::iso(day);
        let mut jobs = vec![];
        for r in rows_of(cx, "job", json!({ "from": on, "to": on }))?.iter().filter(|r| r["day"] == on.as_str() && !["cancelled", "done"].contains(&r["status"].as_str().unwrap_or_default())) {
            jobs.push(app::with(cx, "get", &json!({ "kind": "job", "id": r["id"] }))?);
        }
        let hazards = |j: &Value| list(&j["hazards"]).filter_map(Value::as_str).map(|h| cx.t(&format!("hazard.{h}"), &[])).collect::<Vec<_>>().join(", ");
        let failed = |j: &Value| list(&j["controls"]).filter(|c| c["key"].as_str().is_some_and(|k| j["check"]["answers"][k] == false)).map(|c| s(c, "name")).collect::<Vec<_>>();
        let risks = |j: &Value| list(&j["risks"]).map(|r| s(r, "title")).collect::<Vec<_>>();
        let late: Vec<String> = rows_of(cx, "action", json!({}))?.iter().filter(|a| a["late"] == true).map(|a| s(a, "title")).take(5).collect();
        let lessons: Vec<String> = jobs.iter().flat_map(|j| list(&j["lessons"])).map(|l| s(l, "text")).filter(|t| !t.is_empty()).take(3).collect();
        let given: Vec<Value> = jobs.iter().map(|j| json!({ "work": j["title"], "place": j["place"], "dangers": hazards(j), "risks": risks(j), "not_in_place": failed(j) })).collect();
        let names = jobs.iter().map(|j| s(j, "title")).collect::<Vec<_>>().join(", ");
        let topic = if jobs.is_empty() { cx.t("rules.topic_none", &[]) } else { cx.t("rules.topic", &[("jobs", names)]) };
        let mut notes: Vec<String> = vec![];
        let mut line = |key: &str, var: &str, words: Vec<String>| if !words.is_empty() { notes.push(cx.t(key, &[(var, words.join(", "))])) };
        line("rules.failed_line", "names", jobs.iter().flat_map(&failed).collect());
        line("rules.late_line", "titles", late.clone());
        line("rules.risk_line", "titles", store::used(jobs.iter().flat_map(&risks)));
        line("rules.lesson_line", "text", lessons.iter().take(1).cloned().collect());
        for j in jobs.iter().take(5usize.saturating_sub(notes.len())) {
            notes.push(cx.t("rules.job_line", &[("title", s(j, "title")), ("place", s(j, "place")), ("hazards", hazards(j))]).replace(" ()", "").trim_end_matches([':', ' ']).to_string());
        }
        let ids: Vec<Value> = jobs.iter().map(|j| j["id"].clone()).collect();
        Ok((json!({ "day": on, "work_today": given, "late_actions": late, "learned_before": lessons }), topic, notes.join("\n"), ids))
    })?;
    let nothing = ids.is_empty() && notes.is_empty();
    let facts = input.to_string();
    let made = if nothing { None } else { ask::meeting(app, &input) };
    let made = made.map(|v| (cut(&v["topic"], TITLE_MAX), lines(&v["notes"], &facts, 5))).filter(|(t, n)| !t.is_empty() && !n.is_empty() && holds(t, &facts));
    let by = if made.is_some() { "model" } else { "rules" };
    let (topic, notes) = made.unwrap_or((topic, notes));
    Ok(json!({ "by": by, "topic": topic, "notes": notes, "jobs": ids }))
}

// ---------- tables ----------

fn columns(app: &App, args: &Value) -> Rpc {
    let columns: Vec<String> = list(&args["columns"]).map(|c| cut(c, TITLE_MAX)).collect();
    let mut map = given(app, |cx| Ok(sheet::same_names(cx, &columns)))?;
    let first: Vec<Vec<String>> = list(&args["rows"]).take(3).map(|r| list(r).map(|c| cut(c, TITLE_MAX)).collect()).collect();
    let heard = if columns.is_empty() { None } else { ask::columns(app, &json!({ "columns": columns, "rows": first })) };
    let by = if heard.is_some() { "model" } else { "rules" };
    for (field, at) in heard.iter().filter_map(Value::as_object).flatten() {
        let free = at.as_u64().is_some_and(|i| (i as usize) < columns.len()) && !map.values().any(|x| x == at);
        if free && sheet::FIELDS.contains(&field.as_str()) && !map.contains_key(field) {
            map.insert(field.clone(), at.clone());
        }
    }
    Ok(json!({ "by": by, "map": map }))
}
