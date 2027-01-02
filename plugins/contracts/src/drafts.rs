//! Drafts: from the questions of a form, from an empty sheet, or from what a person says.
use crate::app::Cx;
use crate::contracts::{self, Val};
use crate::db::{all, one};
use crate::doc::{self, Block, Doc, clean, find, fold, gaps, mark_gaps, short, units};
use crate::jobs::{self, Job};
use crate::read::{DATA, WAIT, lang_name, readable, speak};
use crate::rpc::{Out, Rpc, s, user};
use crate::{ask, dates, files, forms, read, review};
use serde_json::{Map, Value, json};

const SAID: usize = 4_000;
/// Letters of a file that goes along with what is said.
const ALONG: usize = 20_000;

struct Draft {
    id: i64,
    title: String,
    form: String,
    answers: Value,
    doc: Doc,
    free: bool,
    rev: i64,
}

fn get(x: &Cx, id: i64) -> Out<Draft> {
    let row = |r: &rusqlite::Row<'_>| {
        Ok(Draft {
            id: r.get(0)?,
            title: r.get(1)?,
            form: r.get(2)?,
            answers: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
            doc: Doc::read(&r.get::<_, String>(4)?),
            free: r.get(5)?,
            rev: r.get(6)?,
        })
    };
    one(x.c, "SELECT id, title, form, answers, doc, free, rev FROM drafts WHERE id = ?1", [id], row)?.ok_or_else(|| user("error.gone"))
}

fn holes(d: &Doc) -> Value {
    gaps(d).into_iter().map(|(f, x, _)| json!({ "f": f, "x": x })).collect()
}

fn view(x: &Cx, id: i64) -> Rpc {
    let d = get(x, id)?;
    let (groups, notes, answers) = match forms::form(&d.form) {
        Some(f) => {
            let made = forms::fill(x, &d.form, &d.answers)?;
            (made.groups, made.notes, Value::Object(forms::answers(f, &x.env.lang, &d.answers)))
        }
        None => (json!([]), json!([]), json!({})),
    };
    Ok(json!({ "id": d.id, "title": d.title, "form": d.form, "form_name": forms::name(x, &d.form), "answers": answers, "groups": groups, "free": d.free || d.form.is_empty(), "rev": d.rev, "gaps": holes(&d.doc), "notes": notes, "doc": d.doc }))
}

fn titled(t: &str) -> Out<String> {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    match units(&t) {
        0 | 1 => Err(user("error.name_empty")),
        n if n > 50 => Err(user("error.name_long")),
        _ => Ok(t),
    }
}

fn insert(x: &Cx, title: &str, form: &str, answers: &Value, d: &Doc, free: bool) -> Out<i64> {
    x.c.execute(
        "INSERT INTO drafts (title, form, answers, doc, free, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (title, form, answers.to_string(), d.json().to_string(), free, x.now),
    )?;
    Ok(x.c.last_insert_rowid())
}

fn start(x: &Cx, a: &Value) -> Rpc {
    let (form, title) = (s(a, "form"), s(a, "title"));
    let id = if let Some(chat) = a["chat"].as_i64() {
        let d: String = one(x.c, "SELECT doc FROM chats WHERE id = ?1 AND kind = 'draft'", [chat], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
        let d = Doc::read(&d);
        if d.b.is_empty() {
            return Err(user("error.no_text"));
        }
        let head = d.b.iter().find(|b| b.t == "h1").map(Block::text).unwrap_or_default();
        let name = if title.is_empty() { short(&head, 50) } else { title };
        insert(x, &titled(&name).unwrap_or_else(|_| dated(x, "")), "", &json!({}), &d, true)?
    } else if form.is_empty() {
        let title = titled(&title)?;
        let d = Doc { b: vec![Block::new("h1", &title), Block { t: "p".into(), ..Block::default() }] };
        insert(x, &title, "", &json!({}), &d, true)?
    } else {
        let made = forms::fill(x, &form, &json!({}))?;
        let title = if title.is_empty() { dated(x, &forms::name(x, &form)) } else { titled(&title)? };
        insert(x, &title, &form, &json!({}), &made.doc, false)?
    };
    Ok(json!({ "id": id }))
}

/// A name for a draft nobody named.
fn dated(x: &Cx, name: &str) -> String {
    format!("{} {}", short(name, 38), dates::iso(x.today)).trim().into()
}

fn conflict(d: &Draft) -> Value {
    json!({ "conflict": { "now": d.doc.text(), "rev": d.rev } })
}

fn fill(x: &Cx, a: &Value) -> Rpc {
    let d = get(x, a["id"].as_i64().unwrap_or(0))?;
    let form = forms::form(&d.form).ok_or_else(|| user("error.bad_value"))?;
    if a["was"].as_i64() != Some(d.rev) {
        return Ok(conflict(&d));
    }
    if d.free && a["force"] != true {
        return Ok(json!({ "free": true }));
    }
    let mut answers = d.answers.as_object().cloned().unwrap_or_default();
    answers.extend(forms::tame(form, &a["answers"]));
    let answers = Value::Object(answers);
    let made = forms::fill(x, &d.form, &answers)?;
    x.c.execute("UPDATE drafts SET answers = ?2, doc = ?3, free = 0, rev = rev + 1, changed = ?4, sample = 0 WHERE id = ?1", (d.id, answers.to_string(), made.doc.json().to_string(), x.now))?;
    Ok(json!({ "doc": made.doc, "groups": made.groups, "gaps": made.gaps, "notes": made.notes, "rev": d.rev + 1 }))
}

fn set(x: &Cx, a: &Value) -> Rpc {
    let mut d = get(x, a["id"].as_i64().unwrap_or(0))?;
    if a["was"].as_i64() != Some(d.rev) {
        return Ok(conflict(&d));
    }
    if let Some(t) = a["title"].as_str() {
        d.title = if t.trim().is_empty() { dated(x, &forms::name(x, &d.form)) } else { titled(t)? };
    }
    if a["doc"].is_object() {
        d.doc = clean(&a["doc"]);
        d.free = true;
    }
    x.c.execute("UPDATE drafts SET title = ?2, doc = ?3, free = ?4, rev = rev + 1, changed = ?5, sample = 0 WHERE id = ?1", (d.id, &d.title, d.doc.json().to_string(), d.free, x.now))?;
    Ok(json!({ "rev": d.rev + 1, "gaps": holes(&d.doc) }))
}

/// Starts a review of a draft.
pub fn to_review(x: &Cx, id: i64) -> Out<i64> {
    let d = get(x, id)?;
    let topic = forms::form(&d.form).map(|f| s(f, "type")).unwrap_or_else(|| "etc".into());
    review::open(x, &d.title, &topic, None, &d.doc)
}

/// A contract out of a draft: what was answered goes along, the rest waits to be checked.
fn keep(x: &Cx, d: &Draft) -> Out<i64> {
    let form = forms::form(&d.form);
    let type_ = form.map(|f| s(f, "type")).unwrap_or_else(|| "etc".into());
    let c = contracts::add(x, &d.title, contracts::basic_folder(x)?, contracts::type_by_key(x, &type_)?, "busy")?;
    let file = files::add_doc(x, c, "text", &d.title, "", &d.doc)?;
    if form.is_none() {
        read::start_fill(x, c, "wait")?;
        return Ok(c);
    }
    let made = forms::fill(x, &d.form, &d.answers)?;
    let mut vals: Vec<_> = made.vals.into_iter().collect();
    vals.sort_by_key(|v| v.0 == "notice");
    for (key, (value, more, quote)) in vals {
        // Words changed by hand since may not say it any more.
        let quote = if find(&d.doc, &quote, "").is_empty() { String::new() } else { quote };
        let v = Val { value, more, by: "me".into(), file: (!quote.is_empty()).then_some(file), quote, doubt: false, at: x.now };
        match contracts::put(x, c, &key, &v) {
            Err(e) if e.1 == "error.storage" => return Err(e),
            _ => {}
        }
    }
    x.c.execute("UPDATE contracts SET state = 'wait' WHERE id = ?1", [c])?;
    Ok(c)
}

fn act(x: &Cx, id: i64, what: &str) -> Rpc {
    let d = get(x, id)?;
    match what {
        "copy" => {
            let title = short(&x.t("srv2.copy", &[("title", short(&d.title, 44))]), 50);
            Ok(json!({ "id": insert(x, &title, &d.form, &d.answers, &d.doc, d.free)? }))
        }
        "reset" => {
            if d.form.is_empty() {
                return Err(user("error.bad_value"));
            }
            let made = forms::fill(x, &d.form, &d.answers)?;
            x.c.execute("UPDATE drafts SET doc = ?2, free = 0, rev = rev + 1, changed = ?3 WHERE id = ?1", (d.id, made.doc.json().to_string(), x.now))?;
            Ok(json!({}))
        }
        "delete" => {
            x.c.execute("DELETE FROM drafts WHERE id = ?1", [d.id])?;
            Ok(json!({}))
        }
        "review" => Ok(json!({ "review": to_review(x, d.id)? })),
        "keep" => Ok(json!({ "contract": keep(x, &d)? })),
        _ => Err(user("error.bad_value")),
    }
}

// ---------- by talking ----------
const SAY: &str = "You write a contract draft for a person who says what they need.
Rules:
- kind: `ask` only when it is unclear WHICH KIND of document they need. Then give question and 2 or 3 options, each a short name of a document. In every other case `draft`: missing facts are no reason to ask. When `draft_now` is given, or the last thing said answers your question, always `draft`.
- text: the whole contract in plain lines. Line 1 is the title. Then one line that names the parties. Then the clauses: the head of a clause on its own line in exactly the style of `head_style`, numbered from 1, and each paragraph on its own line. Paragraphs of a clause with more than one start with `paragraph_style`. At the end the date and one line for each party to sign. Usually 8 to 12 clauses. No markdown. Use the formal written style of contracts (in Korean every sentence ends in 한다, never 합니다).
- Use every fact the person gave. For every fact they did not give (names, addresses, days, amounts) write a blank with its name in brackets and spaces, like [ name of the supplier ], in the language of the contract. Never make up a fact. Do not cite laws by number.
- When `draft_now` is given: change only what the person asks and keep every other line letter by letter.
- reply: 1 sentence to the person about what you wrote or changed.";

/// `[name]` as the model writes it becomes `[ name ]`, the way blanks look here.
fn spaced(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(len) = rest[open + 1..].find(']') else { break };
        let inside = rest[open + 1..open + 1 + len].trim();
        out.push_str(&rest[..open]);
        let blank = inside.chars().count() <= 40 && !inside.contains(['[', '\n']) && !inside.chars().any(|c| c.is_ascii_digit() && inside.len() < 4);
        out.push_str(&if blank { if inside.is_empty() { "[   ]".into() } else { format!("[ {inside} ]") } } else { rest[open..open + len + 2].to_string() });
        rest = &rest[open + len + 2..];
    }
    out + rest
}

/// The form whose name and words come closest to what was said.
fn nearest(x: &Cx, said: &str) -> Option<String> {
    let said = fold(said);
    // "please" is no lease: where words are parted by spaces, one has to begin a word of what was said.
    let begins = |w: &str| said.match_indices(w).any(|(at, _)| !said[..at].chars().next_back().is_some_and(char::is_alphanumeric));
    let heard = |w: &str| if w.is_ascii() || w.chars().all(|c| c < '\u{250}') { begins(w) } else { said.contains(w) };
    let score = |f: &Value| {
        let id = s(f, "id");
        let hits = x.t(&format!("srv2.near.{id}"), &[]).split_whitespace().map(fold).filter(|w| w.chars().count() > 1 && heard(w)).count();
        (hits, id)
    };
    let mut all: Vec<(usize, String)> = forms::listed(x).iter().map(score).filter(|s| s.0 > 0).collect();
    all.sort_by_key(|s| std::cmp::Reverse(s.0));
    all.into_iter().next().map(|s| s.1)
}

fn write(job: &Job) -> Rpc {
    let chat = job.input["chat"].as_i64().unwrap_or(0);
    let env = job.app.env();
    let t = |k: &str, v: &[(&str, String)]| env.texts.t(&env.lang, k, v);
    let (mut turns, mut now) = (vec![], Doc::default());
    job.app.read(|x| {
        let d: String = one(x.c, "SELECT doc FROM chats WHERE id = ?1", [chat], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
        now = Doc::read(&d);
        turns = ask::last_turns(x, chat, 12)?;
        Ok(Value::Null)
    })?;
    let head = t("doc.clause", &[("n", "1".into()), ("title", "…".into())]);
    let own = matches!(env.lang.as_str(), "ko" | "ja");
    let draft = if now.b.is_empty() { Value::Null } else { json!(now.text()) };
    let input = json!({ "conversation": turns, "draft_now": draft, "reference": job.input["along"], "head_style": head, "paragraph_style": if own { "①, ②, ③" } else { "1.1, 1.2, 1.3" } });
    let list = json!({ "type": "array", "items": { "type": "string" } });
    let shape = json!({ "type": "object", "properties": { "kind": { "type": "string", "enum": ["ask", "draft"] }, "question": { "type": "string" }, "options": list, "text": { "type": "string" }, "reply": { "type": "string" } }, "required": ["kind", "question", "options", "text", "reply"], "additionalProperties": false });
    let system = format!("{SAY}\n- Write the contract in {}, unless the person writes or asks for another language.\n- Write question, options and reply in {}\n- `reference` is a file the person added. {DATA}", lang_name(&env.lang), speak(&env.lang));
    let said = job.model(&system, &input, &shape, WAIT);
    let failed = |job: &Job, why: &str| {
        let mut form = None;
        let words = turns.iter().filter(|t| t["who"] == "person").map(|t| s(t, "text")).collect::<Vec<_>>().join(" ");
        job.app.read(|x| {
            form = nearest(x, &words);
            Ok(Value::Null)
        })?;
        Ok(json!({ "chat": chat, "form": form, "error": why }))
    };
    let said = match said {
        Ok(v) => v,
        Err(e) if e.1 == "error.stopped" => return Err(e),
        Err(e) => return failed(job, &e.1),
    };
    let options: Vec<String> = said["options"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|o| short(o.trim(), 60)).filter(|o| !o.is_empty()).take(3).collect();
    let mut d = doc::plain(&spaced(&s(&said, "text")));
    mark_gaps(&mut d);
    let (text, more) = if s(&said, "kind") == "ask" && options.len() > 1 && now.b.is_empty() && !s(&said, "question").is_empty() {
        d = Doc::default();
        (s(&said, "question"), json!({ "ask": options }))
    } else if readable(&d.text()) && d.b.len() > 3 {
        let own = short(&s(&said, "reply"), 600);
        let or = if now.b.is_empty() { "srv2.say.done" } else { "srv2.say.changed" };
        (if own.is_empty() { t(or, &[]) } else { own }, json!({ "draft": true }))
    } else {
        return failed(job, "error.no_ai");
    };
    job.app.write(|x| {
        ask::say(x, chat, "ai", &text, &more)?;
        if !d.b.is_empty() {
            x.c.execute("UPDATE chats SET doc = ?2 WHERE id = ?1", (chat, d.json().to_string()))?;
        }
        Ok(Value::Null)
    })?;
    if !d.b.is_empty() {
        job.app.host.notify("notice.draft_done", json!({}));
    }
    Ok(json!({ "chat": chat }))
}

fn say(x: &Cx, a: &Value) -> Rpc {
    let text = s(a, "text");
    if text.is_empty() {
        return Err(user("error.bad_value"));
    }
    if units(&text) > SAID {
        return Err(user("error.too_long"));
    }
    let along = match a["up"].as_i64() {
        Some(up) => {
            let (name, d) = files::read_up(x, up)?;
            if !readable(&d.text()) {
                return Err(user(read::no_words(&d.text())));
            }
            json!({ "file": name, "text": short(&d.text(), ALONG) })
        }
        None => Value::Null,
    };
    let chat = ask::open(x, a["chat"].as_i64(), "draft", &json!({}), &text)?;
    let job = jobs::start(x, "drafts.say", Some(chat), 1, json!({ "chat": chat, "along": along }), write)?;
    Ok(json!({ "chat": chat, "job": job }))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "drafts.list" => {
            let row = |r: &rusqlite::Row<'_>| {
                let form: String = r.get(2)?;
                Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "form": form, "form_name": forms::name(x, &form), "changed": r.get::<_, i64>(3)?, "sample": r.get::<_, bool>(4)? }))
            };
            Ok(json!({ "rows": all(x.c, "SELECT id, title, form, changed, sample FROM drafts ORDER BY changed DESC, id DESC", [], row)? }))
        }
        "drafts.get" => view(x, a["id"].as_i64().unwrap_or(0)),
        "drafts.start" => start(x, a),
        "drafts.fill" => fill(x, a),
        "drafts.set" => set(x, a),
        "drafts.copy" | "drafts.review" | "drafts.keep" | "drafts.reset" | "drafts.delete" => act(x, a["id"].as_i64().unwrap_or(0), &name["drafts.".len()..]),
        "drafts.export" => {
            let d = get(x, a["id"].as_i64().unwrap_or(0))?;
            review::export(x, &d.title, &d.doc, &[], &s(a, "as"))
        }
        "drafts.say" => say(x, a),
        _ => Err(user("error.failed")),
    }
}

/// One draft of the sample. Everything in `spec` is already words and days.
pub fn sample(x: &Cx, spec: &Value) -> Out<i64> {
    let form = s(spec, "form");
    let empty = Map::new();
    let answers = Value::Object(spec["answers"].as_object().unwrap_or(&empty).clone());
    let made = forms::fill(x, &form, &answers)?;
    let id = insert(x, &short(&s(spec, "title"), 50), &form, &answers, &made.doc, false)?;
    x.c.execute("UPDATE drafts SET sample = 1, changed = ?2 WHERE id = ?1", (id, x.now - spec["ago"].as_i64().unwrap_or(0) * 86_400_000))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::read::tests::{answer, app, wait};
    use std::sync::Arc;

    fn go(app: &Arc<App>, name: &str, a: Value) -> Value {
        app.call(name, &a).unwrap_or_else(|e| panic!("{name}: {}", e.1))
    }

    #[test]
    fn answers_make_a_paper_and_a_contract() {
        let app = app(|_| Err("off".into()));
        let id = go(&app, "drafts.start", json!({ "form": "work" }))["id"].clone();
        let d = go(&app, "drafts.get", json!({ "id": id }));
        assert_eq!((d["answers"]["tax"].clone(), d["free"].clone(), d["rev"].clone()), (json!("extra"), json!(false), json!(1)));
        assert!(d["title"].as_str().unwrap().starts_with("용역계약서 20"));
        let a = json!({ "b_name": "모아디자인", "price": "9000000", "start": "2027-01-04", "end": "2027-12-31" });
        let f = go(&app, "drafts.fill", json!({ "id": id, "answers": a, "was": 1 }));
        assert_eq!(f["rev"], 2);
        assert!(f["doc"].to_string().contains("9,900,000원"));
        assert_eq!(go(&app, "drafts.fill", json!({ "id": id, "answers": {}, "was": 1 }))["conflict"]["rev"], 2);
        let mut doc = f["doc"].clone();
        doc["b"][0]["s"][0]["x"] = json!("고친 제목");
        assert_eq!(go(&app, "drafts.set", json!({ "id": id, "doc": doc, "was": 2 }))["rev"], 3);
        assert_eq!(go(&app, "drafts.fill", json!({ "id": id, "answers": { "price": "1" }, "was": 3 })), json!({ "free": true }));
        let copy = go(&app, "drafts.copy", json!({ "id": id }))["id"].clone();
        assert!(go(&app, "drafts.get", json!({ "id": copy }))["title"].as_str().unwrap().ends_with("사본"));
        go(&app, "drafts.reset", json!({ "id": id }));
        let d = go(&app, "drafts.get", json!({ "id": id }));
        assert_eq!((d["free"].clone(), d["doc"]["b"][0]["s"][0]["x"].clone()), (json!(false), json!("용역계약서")));
        let c = go(&app, "drafts.keep", json!({ "id": id }))["contract"].clone();
        let c = go(&app, "contracts.get", json!({ "id": c }));
        assert_eq!((c["state"].clone(), c["vals"]["party"]["value"].clone(), c["vals"]["amount"]["value"].clone(), c["vals"]["ends"]["by"].clone()), (json!("wait"), json!("모아디자인"), json!("9900000"), json!("me")));
        let r = go(&app, "drafts.review", json!({ "id": id }))["review"].clone();
        assert_eq!(go(&app, "reviews.get", json!({ "id": r }))["topic"], "work");
        assert!(go(&app, "drafts.export", json!({ "id": id, "as": "txt" }))["files"][0].as_str().unwrap().ends_with(".txt"));
        go(&app, "drafts.delete", json!({ "id": id }));
        assert_eq!(app.call("drafts.get", &json!({ "id": id })).unwrap_err().1, "error.gone");
    }

    #[test]
    fn an_empty_sheet_needs_a_name() {
        let app = app(|_| Err("off".into()));
        let why = |a: Value| app.call("drafts.start", &a).unwrap_err().1;
        assert_eq!([why(json!({})), why(json!({ "title": "가" })), why(json!({ "title": "가".repeat(51) })), why(json!({ "form": "none" }))], ["error.name_empty", "error.name_empty", "error.name_long", "error.gone"]);
        let id = go(&app, "drafts.start", json!({ "title": "각서" }))["id"].clone();
        let d = go(&app, "drafts.get", json!({ "id": id }));
        assert_eq!((d["free"].clone(), d["groups"].clone(), d["form"].clone()), (json!(true), json!([]), json!("")));
        assert_eq!(app.call("drafts.reset", &json!({ "id": id })).unwrap_err().1, "error.bad_value");
    }

    #[test]
    fn a_draft_by_talking() {
        let app = app(|_| Ok(json!({ "kind": "ask", "question": "어떤 문서가 필요하세요?", "options": ["비밀유지계약서", "용역계약서"], "text": "", "reply": "" })));
        let out = go(&app, "drafts.say", json!({ "text": "계약서 써 줘" }));
        assert_eq!(wait(&app, &out)["result"], json!({ "chat": out["chat"] }));
        let c = go(&app, "chats.get", json!({ "id": out["chat"] }));
        assert_eq!((c["turns"][1]["more"]["ask"][1].clone(), c["doc"].clone()), (json!("용역계약서"), Value::Null));
        assert_eq!(app.call("drafts.start", &json!({ "chat": out["chat"] })).unwrap_err().1, "error.no_text");
        let text = "용역계약서\n[갑의 이름](이하 “갑”)과 모아디자인(이하 “을”)은 계약한다.\n제1조 (목적)\n을은 디자인을 한다.\n제2조 (대금)\n① 대금은 9,000,000원으로 한다.\n② [지급하는 날]에 준다.";
        answer(&app, move |p| {
            assert!(p["input"].as_str().unwrap().contains("용역계약서"));
            Ok(json!({ "kind": "draft", "question": "", "options": [], "text": text, "reply": "초안이에요." }))
        });
        let out = go(&app, "drafts.say", json!({ "chat": out["chat"], "text": "용역계약서" }));
        wait(&app, &out);
        let c = go(&app, "chats.get", json!({ "id": out["chat"] }));
        assert_eq!((c["turns"].as_array().unwrap().len(), c["doc"]["b"][1]["s"][0].clone()), (4, json!({ "x": "[ 갑의 이름 ]", "gap": true })));
        let id = go(&app, "drafts.start", json!({ "chat": out["chat"] }))["id"].clone();
        let d = go(&app, "drafts.get", json!({ "id": id }));
        assert_eq!((d["title"].clone(), d["gaps"].as_array().unwrap().len()), (json!("용역계약서"), 2));
        assert_eq!(go(&app, "chats.list", json!({ "kind": "draft" }))["rows"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_form_is_offered_when_the_model_fails() {
        let app = app(|_| Err("off".into()));
        let go2 = |t: &str| wait(&app, &go(&app, "drafts.say", json!({ "text": t })))["result"].clone();
        let r = go2("사무실 월세 계약서");
        assert_eq!((r["form"].clone(), r["error"].clone()), (json!("lease"), json!("error.no_ai")));
        assert_eq!(go2("디자인 외주, 석 달, 900만 원")["form"], "work");
        assert_eq!(go2("그냥 아무거나")["form"], Value::Null);
        answer(&app, |_| Ok(json!({ "kind": "draft", "text": "모름" })));
        assert_eq!(go2("비밀유지")["form"], "nda");
    }
}
