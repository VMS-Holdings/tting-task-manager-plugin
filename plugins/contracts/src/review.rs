//! Reviews: the questions first, then what is unfavourable, then judging it piece by piece, and versions of the paper.
use crate::app::Cx;
use crate::contracts;
use crate::db::{all, count, one};
use crate::diff;
use crate::doc::{self, Doc, clean, find, fold, gaps, heads, lang_of, parts, place, places, refs, short, units, words_at};
use crate::issues::{self, Choice, Issue, RISKS, same_mark};
use crate::jobs::{self, Job};
use crate::read::{AT_ONCE, DATA, lang_name, readable, speak};
use crate::rpc::{Out, Rpc, s, user};
use crate::{docx, facts, files, forms, read};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::time::Instant;

const STEPS: [&str; 8] = ["mode", "side", "topics", "notes", "run", "judge", "check", "finish"];
/// Seconds one review may take.
const LIMIT: u64 = 600;
const MOST: usize = 30;
const NAME: usize = 80;

pub struct Review {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub contract: Option<i64>,
    pub topic: String,
    pub step: String,
    /// mode, side, topics, notes, and `kept`: what earlier versions already took in.
    pub answers: Value,
    pub parties: Value,
    pub doc: Doc,
    pub rev: i64,
    pub dirty: bool,
    pub summary: String,
    pub checks: Value,
    since: i64,
    pub changed: i64,
    pub sample: bool,
}

pub fn get(x: &Cx, id: i64) -> Out<Review> {
    let json = |t: String| serde_json::from_str(&t).unwrap_or_default();
    let row = |r: &rusqlite::Row<'_>| {
        Ok(Review {
            id: r.get(0)?,
            name: r.get(1)?,
            status: r.get(2)?,
            contract: r.get(3)?,
            topic: r.get(4)?,
            step: r.get(5)?,
            answers: json(r.get(6)?),
            parties: json(r.get(7)?),
            doc: Doc::read(&r.get::<_, String>(8)?),
            rev: r.get(9)?,
            dirty: r.get(10)?,
            summary: r.get(11)?,
            checks: json(r.get(12)?),
            changed: r.get(13)?,
            sample: r.get(14)?,
            since: r.get(15)?,
        })
    };
    one(x.c, "SELECT id, name, status, contract, topic, step, answers, parties, doc, rev, dirty, summary, checks, changed, sample, since FROM reviews WHERE id = ?1", [id], row)?.ok_or_else(|| user("error.gone"))
}

pub fn touch(x: &Cx, id: i64) -> Out<()> {
    x.c.execute("UPDATE reviews SET changed = ?2 WHERE id = ?1", (id, x.now))?;
    Ok(())
}

pub fn keep_doc(x: &Cx, r: &Review) -> Out<i64> {
    x.c.execute("UPDATE reviews SET doc = ?2, rev = rev + 1, dirty = 1 WHERE id = ?1", (r.id, r.doc.json().to_string()))?;
    Ok(r.rev + 1)
}

/// Something is open again, so the review is back at judging.
pub fn back_to_judge(x: &Cx, id: i64) -> Out<()> {
    x.c.execute("UPDATE reviews SET step = 'judge' WHERE id = ?1", [id])?;
    Ok(())
}

fn topics(topic: &str) -> (&'static str, &'static [&'static str]) {
    match topic {
        "nda" => ("nda", &["tech", "client", "price", "plan", "people"]),
        "work" => ("work", &["pay", "rights", "schedule", "duty"]),
        "lease" => ("lease", &["deposit", "repair", "leave", "restore"]),
        _ => ("etc", &["amount", "term", "duty", "end"]),
    }
}

fn side_name(r: &Review) -> String {
    r.parties.as_array().into_iter().flatten().find(|p| p["key"] == r.answers["side"]).map(|p| s(p, "name")).unwrap_or_default()
}

fn last_version(x: &Cx, id: i64) -> Out<i64> {
    Ok(count(x.c, "SELECT ifnull(max(n), 0) FROM versions WHERE review = ?1", [id])?)
}

/// Everything the page of a review shows.
pub fn view(x: &Cx, id: i64) -> Rpc {
    let r = get(x, id)?;
    let (set, keys) = topics(&r.topic);
    let options: Vec<Value> = keys.iter().map(|k| json!({ "value": k, "name": x.t(&format!("srv2.topic.{set}.{k}.name"), &[]), "about": x.t(&format!("srv2.topic.{set}.{k}.about"), &[]) })).collect();
    let row = |v: &rusqlite::Row<'_>| {
        Ok(json!({ "n": v.get::<_, i64>(0)?, "name": v.get::<_, String>(1)?, "who": v.get::<_, String>(2)?, "memo": v.get::<_, String>(3)?, "at": v.get::<_, i64>(4)?, "found": v.get::<_, i64>(5)?, "applied": v.get::<_, i64>(6)? }))
    };
    let versions = all(x.c, "SELECT n, name, who, memo, at, found, applied FROM versions WHERE review = ?1 ORDER BY n", [id], row)?;
    let chat: Option<i64> = one(x.c, "SELECT id FROM chats WHERE kind = 'ask' AND json_extract(scope, '$.kind') = 'review' AND json_extract(scope, '$.id') = ?1 ORDER BY id DESC LIMIT 1", [id], |c| c.get(0))?;
    let list: Vec<Value> = issues::of(x, id)?.iter().map(|i| i.view(x, &r.doc)).collect();
    let mut checks = r.checks.clone();
    for c in checks.pointer_mut("/rows").and_then(Value::as_array_mut).into_iter().flatten() {
        // The paper may have changed since it was checked.
        let quote = s(c, "quote");
        let at = if quote.is_empty() { vec![] } else { find(&r.doc, &quote, &s(c, "place")) };
        c["gone"] = json!(!quote.is_empty() && at.is_empty());
        c["at"] = json!(at);
        if let Some(c) = c.as_object_mut() {
            c.retain(|k, _| ["text", "at", "by", "gone"].contains(&k.as_str()));
        }
    }
    Ok(json!({ "id": r.id, "name": r.name, "status": r.status, "contract": r.contract, "topic": r.topic, "step": r.step, "mode": s(&r.answers, "mode"), "side": s(&r.answers, "side"), "notes": s(&r.answers, "notes"),
        "topics": if r.answers["topics"].is_array() { r.answers["topics"].clone() } else { json!([]) }, "parties": r.parties, "topic_options": options, "doc": r.doc, "rev": r.rev, "dirty": r.dirty,
        "version": last_version(x, id)?, "can_diff": versions.len() > 1, "summary": r.summary, "issues": list, "checks": checks, "versions": versions, "job": jobs::last(x.c, "reviews.run", id)?, "chat": chat, "since": r.since, "sample": r.sample }))
}

fn list(x: &Cx) -> Rpc {
    let mut rows = vec![];
    for id in all(x.c, "SELECT id FROM reviews ORDER BY changed DESC, id DESC", [], |r| r.get::<_, i64>(0))? {
        let r = get(x, id)?;
        let left = count(x.c, "SELECT count(*) FROM issues WHERE review = ?1 AND state = 'open'", [id])?;
        rows.push(json!({ "id": id, "name": r.name, "status": r.status, "side": side_name(&r), "version": last_version(x, id)?, "left": left, "changed": r.changed, "sample": r.sample }));
    }
    Ok(json!({ "rows": rows }))
}

fn named(text: &str) -> Out<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match units(&name) {
        0 => Err(user("error.name_empty")),
        n if n > NAME => Err(user("error.name_long")),
        _ => Ok(name),
    }
}

fn parties(d: &Doc) -> Value {
    facts::parties(d).into_iter().zip(["a", "b", "c", "d"]).map(|((name, role), key)| json!({ "key": key, "name": name, "role": role })).collect()
}

/// A new review with its first version.
pub fn open(x: &Cx, name: &str, topic: &str, contract: Option<i64>, d: &Doc) -> Out<i64> {
    if !readable(&d.text()) {
        return Err(user(read::no_words(&d.text())));
    }
    let name = named(&short(name, NAME))?;
    x.c.execute(
        "INSERT INTO reviews (name, contract, topic, parties, doc, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (&name, contract, topic, parties(d).to_string(), d.json().to_string(), x.now),
    )?;
    let id = x.c.last_insert_rowid();
    version(x, id, &name, "", "", d, 0, 0, x.now)?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
fn version(x: &Cx, id: i64, name: &str, who: &str, memo: &str, d: &Doc, found: i64, applied: i64, at: i64) -> Out<i64> {
    let n = last_version(x, id)? + 1;
    x.c.execute(
        "INSERT INTO versions (review, n, name, who, memo, doc, found, applied, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        (id, n, name, who, memo, d.json().to_string(), found, applied, at),
    )?;
    Ok(n)
}

/// Which questions fit a paper that no contract type is known for.
fn topic_of(d: &Doc) -> &'static str {
    let title = d.b.iter().take(3).map(|b| b.text()).collect::<Vec<_>>().join(" ").to_lowercase();
    let any = |l: &[&str]| l.iter().any(|w| title.contains(w));
    if any(&["비밀", "기밀", "秘密", "保密", "confiden", "non-disclosure", "nda", "sigilo"]) {
        "nda"
    } else if any(&["임대", "賃貸", "租赁", "lease", "arrendamiento", "alquiler", "bail", "locação", "aluguel"]) {
        "lease"
    } else if any(&["용역", "외주", "위탁", "委託", "服务", "service", "servicio", "prestation", "serviço", "statement of work"]) {
        "work"
    } else {
        "etc"
    }
}

fn start(x: &Cx, a: &Value) -> Rpc {
    let given = s(a, "name");
    let or = |own: String| if given.is_empty() { own } else { given.clone() };
    let id = if let Some(id) = a["contract"].as_i64() {
        let c = contracts::get(x, id)?;
        let all = files::of(x, id)?;
        let wanted = a["file"].as_i64();
        let all: Vec<_> = all.into_iter().filter(|f| wanted.is_none_or(|w| w == f.id)).collect();
        let words: String = all.iter().map(|f| f.doc.text()).collect();
        let f = all.into_iter().find(|f| readable(&f.doc.text())).ok_or_else(|| user(read::no_words(&words)))?;
        let topic: String = one(x.c, "SELECT key FROM types WHERE id = ?1", [c.type_], |r| r.get(0))?.unwrap_or_default();
        let topic = if topic.is_empty() || topic == "etc" { topic_of(&f.doc).to_string() } else { topic };
        open(x, &or(c.name), &topic, Some(id), &f.doc)?
    } else if let Some(id) = a["draft"].as_i64() {
        crate::drafts::to_review(x, id)?
    } else if let Some(up) = a["up"].as_i64() {
        let (name, d) = files::read_up(x, up)?;
        open(x, &or(stem(&name)), topic_of(&d), None, &d)?
    } else {
        let d = doc::plain(&s(a, "text"));
        let first = d.b.iter().map(|b| b.text()).find(|t| !t.trim().is_empty()).unwrap_or_default();
        open(x, &or(short(&first, 40)), topic_of(&d), None, &d)?
    };
    Ok(json!({ "id": id }))
}

fn stem(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, end)) if !stem.trim().is_empty() && end.len() <= 5 => stem.trim().into(),
        _ => name.trim().into(),
    }
}

fn save_answers(x: &Cx, id: i64, answers: &Value, step: &str) -> Out<()> {
    x.c.execute("UPDATE reviews SET answers = ?2, step = ?3, changed = ?4 WHERE id = ?1", (id, answers.to_string(), step, x.now))?;
    Ok(())
}

fn answer(x: &Cx, a: &Value) -> Rpc {
    let mut r = get(x, a["id"].as_i64().unwrap_or(0))?;
    let bad = || user("error.bad_value");
    let (step, v) = (s(a, "step"), &a["value"]);
    let place = |k: &str| STEPS.iter().position(|s| *s == k).unwrap_or(0);
    if !STEPS[..4].contains(&step.as_str()) || place(&r.step) > 4 || place(&step) > place(&r.step) {
        return Err(bad());
    }
    if !r.answers.is_object() {
        r.answers = json!({});
    }
    r.answers[&step] = match step.as_str() {
        "mode" if v == "all" => v.clone(),
        "mode" if v == "diff" && last_version(x, r.id)? > 1 => v.clone(),
        "side" if r.parties.as_array().into_iter().flatten().any(|p| p["key"] == *v) => v.clone(),
        "topics" => {
            let known = topics(&r.topic).1;
            v.as_array().ok_or_else(bad)?.iter().filter(|t| t.as_str().is_some_and(|t| known.contains(&t))).cloned().collect()
        }
        "notes" => {
            let t = v.as_str().unwrap_or_default().trim();
            if units(t) > 2_000 {
                return Err(user("error.too_long"));
            }
            json!(t)
        }
        _ => return Err(bad()),
    };
    save_answers(x, r.id, &r.answers, STEPS[place(&step) + 1])?;
    view(x, r.id)
}

fn set(x: &Cx, a: &Value) -> Rpc {
    let r = get(x, a["id"].as_i64().unwrap_or(0))?;
    if let Some(status) = a["status"].as_str() {
        if !["open", "sent", "done", "stop"].contains(&status) {
            return Err(user("error.bad_value"));
        }
        x.c.execute("UPDATE reviews SET status = ?2 WHERE id = ?1", (r.id, status))?;
    }
    if let Some(list) = a["parties"].as_array() {
        let mut keys = BTreeSet::new();
        let mut out = vec![];
        for p in list.iter().take(6) {
            let (key, name) = (s(p, "key"), named(&s(p, "name"))?);
            if key.is_empty() || key.len() > 8 || !keys.insert(key.clone()) {
                return Err(user("error.bad_value"));
            }
            out.push(json!({ "key": key, "name": name, "role": short(&s(p, "role"), 80) }));
        }
        x.c.execute("UPDATE reviews SET parties = ?2 WHERE id = ?1", (r.id, Value::Array(out).to_string()))?;
    }
    touch(x, r.id)?;
    Ok(json!({}))
}

/// What was taken in goes on to the next round; the issues themselves go.
fn close_round(x: &Cx, r: &mut Review) -> Out<()> {
    x.c.execute("UPDATE jobs SET state = 'stop' WHERE ref = ?1 AND kind IN ('reviews.run', 'reviews.check') AND state = 'run'", [r.id])?;
    let mut kept = r.answers["kept"].as_array().cloned().unwrap_or_default();
    for i in issues::of(x, r.id)?.into_iter().filter(|i| i.state == "done" && !i.new.is_empty()) {
        kept.retain(|k| k["place"] != json!(i.place));
        kept.push(json!({ "place": i.place, "title": i.title, "text": short(&i.new, 400) }));
    }
    let skip = kept.len().saturating_sub(40);
    kept.drain(..skip);
    if !r.answers.is_object() {
        r.answers = json!({});
    }
    r.answers["kept"] = json!(kept);
    x.c.execute("DELETE FROM issues WHERE review = ?1", [r.id])?;
    x.c.execute("UPDATE reviews SET summary = '', checks = 'null', since = ?2 WHERE id = ?1", (r.id, x.now))?;
    Ok(())
}

fn restart(x: &Cx, a: &Value) -> Rpc {
    let mut r = get(x, a["id"].as_i64().unwrap_or(0))?;
    let step = Some(s(a, "step")).filter(|k| !k.is_empty()).unwrap_or_else(|| "mode".into());
    if !STEPS[..5].contains(&step.as_str()) {
        return Err(user("error.bad_value"));
    }
    close_round(x, &mut r)?;
    save_answers(x, r.id, &r.answers, &step)?;
    Ok(json!({}))
}

// ---------- the review itself ----------
const GIST: &str = "You are given the beginning of a contract and its parties.
- summary: 1 or 2 sentences that say what kind of contract this is and what each party gives and gets.
- roles: for each party key, what it does in this contract, in 2 to 5 words, like \"gives the information\".";

const FIND: &str = "You review a contract for ONE party, `our_side`. Find the passages that are bad for that party.
Rules:
- Go through every clause. Report only what really hurts `our_side`: rights it loses, duties or costs that weigh only on it, deadlines or limits that work against it, vague wording the other party can use. A fair clause, or one that favours `our_side`, is not a problem, and neither is one that could only be a little better. Most contracts have 2 to 6 real problems. Finding nothing is a fine answer.
- One issue for one passage. Look hardest at `cares_about` and follow `notes`. Do not raise what `agreed` already settled.
- quote: the passage to change, one full sentence or paragraph, copied letter by letter from one `text`.
- new: the full text that replaces the quote. Change only what is needed, keep the style and the paragraph mark, and ask for something the other party could accept.
- risk: high = serious loss or an essential right gone (seldom more than 2 or 3), mid = real disadvantage, low = small but better fixed.
- title: a short plain sentence that names the problem, at most 30 letters. problem: 1 or 2 sentences on what can happen to `our_side`. advice: 1 sentence on what to ask for.";

const MISSING: &str = "You review a contract for ONE party, `our_side`. Find protections that this kind of contract normally has, that `our_side` needs, and that this contract does not have at all.
Rules:
- At most 2, and only what a careful lawyer would insist on. If any clause deals with the matter, even badly or in part, it is NOT missing. Do not repeat anything in `already_raised` or `agreed`. Finding nothing is a fine answer.
- head: the title of the new clause as the contract would write it, a noun phrase of 1 to 5 words, without a number or brackets.
- new: the words of the new clause, 1 or 2 sentences in the style of the contract, without a number or title. Use the same names for the parties as the contract.
- risk: high, mid or low. title: a short plain sentence that names what is missing, at most 30 letters. problem: 1 or 2 sentences on what can happen without it. advice: 1 sentence on what to ask for.";

const DIFF: &str = "The other party sent back a contract with changes. You advise ONE party, `our_side`. For each change give your view.
Rules:
- One row for each change, with its n.
- risk: high = serious loss for `our_side`, mid = real disadvantage, low = harmless or better for `our_side`.
- title: a short plain sentence that names what changed, at most 30 letters. problem: 1 or 2 sentences on what the change means for `our_side`. advice: 1 sentence.
- if_ours: 1 sentence on what follows when `our_side` insists on `ours`. if_theirs: 1 sentence on what follows when it accepts `theirs`.
- fresh: a wording in the middle that both could accept, the whole passage, in the style of the contract. Leave it empty when there is no sensible middle. if_fresh: 1 sentence on what follows with it.";

const CHECK: &str = "A contract was edited in several places. Find passages that now contradict each other: periods, dates, amounts, percentages, defined words, or who has which duty.
Rules:
- Only clear contradictions between two passages of this text. Unusual, missing or unfavourable terms are not contradictions. Finding nothing is a fine answer.
- text: 1 sentence that names both places and says how they differ.
- quote: one of the two passages, copied letter by letter from one `text`.";

fn text() -> Value {
    json!({ "type": "string" })
}
fn risk() -> Value {
    json!({ "type": "string", "enum": ["high", "mid", "low"] })
}
/// `{ rows: [{ … }] }` where every part is there.
fn rows(props: &[(&str, Value)]) -> Value {
    let list: Map<String, Value> = props.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    let need: Vec<&str> = props.iter().map(|p| p.0).collect();
    json!({ "type": "object", "properties": { "rows": { "type": "array", "items": { "type": "object", "properties": list, "required": need, "additionalProperties": false } } }, "required": ["rows"], "additionalProperties": false })
}

struct Run<'a> {
    job: &'a Job,
    since: Instant,
    r: Review,
    /// Every instruction ends with the languages to use and the rule about the contract's words.
    tail: String,
}

impl Run<'_> {
    fn ask(&self, system: &str, input: &Value, shape: &Value) -> Rpc {
        let mut out = Err(user("error.no_ai"));
        for _ in 0..2 {
            let left = LIMIT.saturating_sub(self.since.elapsed().as_secs());
            if left < 5 {
                break;
            }
            out = self.job.model(&format!("{system}\n{}\n{DATA}", self.tail), input, shape, left.min(240));
            if out.as_ref().is_ok_and(Value::is_object) || out.as_ref().is_err_and(|e| e.1 == "error.stopped") {
                return out;
            }
        }
        out.and_then(|v| if v.is_object() { Ok(v) } else { Err(user("error.no_ai")) })
    }

    fn about(&self) -> Map<String, Value> {
        let r = &self.r;
        let us = r.parties.as_array().into_iter().flatten().find(|p| p["key"] == r.answers["side"]).cloned().unwrap_or_default();
        let chosen: Vec<&str> = r.answers["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let (set, _) = topics(&r.topic);
        let env = self.job.app.env();
        let cares: Vec<String> = chosen.iter().map(|k| env.texts.t(&env.lang, &format!("srv2.topic.{set}.{k}.name"), &[])).collect();
        let mut m = Map::new();
        m.insert("our_side".into(), json!({ "name": us["name"], "called": us["role"] }));
        m.insert("cares_about".into(), json!(cares));
        m.insert("notes".into(), r.answers["notes"].clone());
        m.insert("agreed".into(), if r.answers["kept"].is_array() { r.answers["kept"].clone() } else { json!([]) });
        m
    }

    fn with(&self, more: Value) -> Value {
        let mut m = self.about();
        m.extend(more.as_object().cloned().unwrap_or_default());
        Value::Object(m)
    }
}

fn numbered(list: &[(String, String)]) -> Value {
    list.iter().map(|(p, t)| json!({ "place": p, "text": t })).collect()
}

/// What the model raised, kept only when its quote stands in the paper.
fn raised(d: &Doc, said: &Value) -> Vec<Issue> {
    let mut out = vec![];
    for v in said["rows"].as_array().into_iter().flatten() {
        let at = find(d, &s(v, "quote"), &s(v, "place"));
        let (new, title) = (s(v, "new"), issues::title(&s(v, "title")));
        let Some(first) = at.first().filter(|_| fold(&s(v, "quote")).chars().count() >= 4 && !title.is_empty()) else { continue };
        let old = words_at(d, &at);
        let new = same_mark(&old, &new);
        if new.is_empty() || fold(&new) == fold(&old) || units(&new) > 12_000 {
            continue;
        }
        out.push(Issue { risk: risk_of(v), title, place: place(d, first.block), old, new, problem: short(&s(v, "problem"), 1_000), advice: short(&s(v, "advice"), 1_000), ..Issue::default() });
    }
    out
}

fn risk_of(v: &Value) -> String {
    Some(s(v, "risk")).filter(|r| RISKS.contains(&r.as_str())).unwrap_or_else(|| "ask".into())
}

fn weight(risk: &str) -> usize {
    RISKS.iter().position(|r| *r == risk).unwrap_or(3)
}

/// Two that touch the same words become the more serious one.
fn merged(d: &Doc, list: Vec<Issue>) -> Vec<Issue> {
    let mut out: Vec<(Vec<doc::At>, Issue)> = vec![];
    for i in list {
        let at = if i.old.is_empty() { vec![] } else { i.at(d) };
        let meets = |b: &[doc::At]| at.iter().any(|a| b.iter().any(|b| a.block == b.block && a.from < b.to && b.from < a.to));
        let same = out.iter().position(|(b, o)| meets(b) || at.is_empty() && fold(&o.new) == fold(&i.new));
        match same {
            Some(n) if weight(&i.risk) < weight(&out[n].1.risk) => out[n] = (at, i),
            Some(_) => {}
            None => out.push((at, i)),
        }
    }
    let mut out: Vec<Issue> = out.into_iter().map(|o| o.1).collect();
    out.sort_by_key(|i| weight(&i.risk));
    out.truncate(MOST);
    out
}

fn run_all(run: &mut Run) -> Out<(Vec<Issue>, String)> {
    let d = run.r.doc.clone();
    let pieces = parts(&d, AT_ONCE);
    run.job.step(1);
    let keys: Vec<Value> = run.r.parties.as_array().into_iter().flatten().map(|p| json!({ "key": p["key"], "name": p["name"], "called": p["role"] })).collect();
    let shape = json!({ "type": "object", "properties": { "summary": text(), "roles": { "type": "array", "items": { "type": "object", "properties": { "key": text(), "role": text() }, "required": ["key", "role"], "additionalProperties": false } } }, "required": ["summary", "roles"], "additionalProperties": false });
    let start: String = short(&d.text(), 12_000);
    let gist = run.ask(GIST, &json!({ "parties": keys, "contract": start }), &shape)?;
    let id = run.r.id;
    let mut named = run.r.parties.clone();
    for p in named.as_array_mut().into_iter().flatten() {
        let role = gist["roles"].as_array().into_iter().flatten().find(|g| g["key"] == p["key"]).map(|g| short(&s(g, "role"), 40)).unwrap_or_default();
        let called = s(p, "role");
        if !role.is_empty() && !called.contains(" · ") {
            p["role"] = json!(if called.is_empty() { role } else { format!("{called} · {role}") });
        }
    }
    run.job.app.write(|x| {
        x.c.execute("UPDATE reviews SET parties = ?2 WHERE id = ?1", (id, named.to_string()))?;
        Ok(Value::Null)
    })?;
    run.r.parties = named;

    run.job.step(2);
    let shape = rows(&[("place", text()), ("quote", text()), ("risk", risk()), ("title", text()), ("problem", text()), ("advice", text()), ("new", text())]);
    let mut found = vec![];
    for p in &pieces {
        let said = run.ask(FIND, &run.with(json!({ "clauses": numbered(p) })), &shape)?;
        found.extend(raised(&d, &said));
    }

    run.job.step(3);
    let names: Vec<String> = doc::clauses(&d).into_iter().map(|c| c.place).filter(|p| !p.is_empty()).collect();
    let shape = rows(&[("head", text()), ("risk", risk()), ("title", text()), ("problem", text()), ("advice", text()), ("new", text())]);
    let titles: Vec<&str> = found.iter().map(|i| i.title.as_str()).collect();
    // One look at the whole. Of a very long contract, the heads and the start of each clause.
    let whole: Value = if pieces.len() == 1 {
        numbered(&pieces[0])
    } else {
        let each = AT_ONCE / names.len().max(1);
        doc::clauses(&d).iter().map(|c| json!({ "place": c.place, "text": short(&d.b[c.from..c.to].iter().map(|b| b.text()).collect::<Vec<_>>().join("\n"), each) })).collect()
    };
    let said = run.ask(MISSING, &run.with(json!({ "clauses": whole, "already_raised": titles })), &shape)?;
    for v in said["rows"].as_array().into_iter().flatten().take(3) {
        let (head, new, title) = (issues::title(&s(v, "head")), s(v, "new"), issues::title(&s(v, "title")));
        let new = new.trim_start()[issues::mark(&new).len()..].trim().to_string();
        if new.is_empty() || title.is_empty() || !find(&d, &new, "").is_empty() {
            continue;
        }
        let place = doc::tail(&d).map(|n| place(&d, n)).unwrap_or_default();
        found.push(Issue { risk: risk_of(v), title, place, head, kind: "add".into(), new, problem: short(&s(v, "problem"), 1_000), advice: short(&s(v, "advice"), 1_000), ..Issue::default() });
    }
    Ok((found, s(&gist, "summary")))
}

/// Every place where two versions differ, as something to choose. This needs no model.
fn changes(x: &Cx, ours: &Doc, theirs: &Doc) -> Vec<Issue> {
    let (mine, names) = (places(ours), places(theirs));
    let (mut out, mut last): (Vec<Issue>, String) = (vec![], String::new());
    let mut open: Option<(bool, String)> = None;
    let bare = |t: &str, p: &str| fold(t).replacen(&fold(p), "", 1);
    for r in diff::rows(ours, theirs) {
        let text = |d: &Doc, n: Option<usize>| n.map(|n| d.b[n].text()).unwrap_or_default();
        let (l, t) = (text(ours, r.left), text(theirs, r.right));
        // A clause that only got another number is not a change to judge.
        let moved = matches!((r.left, r.right), (Some(a), Some(b)) if ours.b[a].t == "h2" && bare(&l, &mine[a]) == bare(&t, &names[b]));
        if r.changed && !moved {
            let place = r.right.map(|n| names[n].clone()).or(r.left.map(|n| mine[n].clone())).unwrap_or_default();
            let kind = (r.right.is_none(), issues::clause(&place));
            let alone = r.left.is_none() || r.right.is_none();
            match out.last_mut().filter(|_| alone && open.as_ref() == Some(&kind)) {
                Some(i) => {
                    let (n, more) = if r.right.is_none() { (0, &l) } else { (1, &t) };
                    i.choices[n].x = format!("{}\n{more}", i.choices[n].x);
                    if n == 1 {
                        i.old = i.choices[1].x.clone();
                    }
                }
                None => {
                    let title = if place.is_empty() { x.t("srv2.pick_bare", &[]) } else { x.t("srv2.pick", &[("place", place.clone())]) };
                    let pick = |key: &str, x: &str| Choice { key: key.into(), x: x.into(), about: String::new() };
                    out.push(Issue { title, place, kind: "pick".into(), old: t.clone(), after: if r.right.is_none() { last.clone() } else { String::new() }, choices: vec![pick("mine", &l), pick("theirs", &t)], ..Issue::default() });
                }
            }
            open = alone.then_some(kind);
        } else {
            open = None;
        }
        if !t.trim().is_empty() {
            last = t;
        }
    }
    out
}

fn run_diff(run: &mut Run) -> Out<(usize, bool)> {
    let id = run.r.id;
    let mut list: Vec<Issue> = vec![];
    let r = &run.r;
    run.job.app.write(|x| {
        let docs = all(x.c, "SELECT doc FROM versions WHERE review = ?1 ORDER BY n DESC LIMIT 2", [id], |r| r.get::<_, String>(0))?;
        let ours = docs.get(1).map(|d| Doc::read(d)).ok_or_else(|| user("error.bad_value"))?;
        get(x, id)?;
        x.c.execute("DELETE FROM issues WHERE review = ?1 AND state = 'open' AND by <> 'me'", [id])?;
        for mut i in changes(x, &ours, &r.doc).into_iter().take(200) {
            i.review = id;
            i.id = issues::put(x, &i)?;
            list.push(i);
        }
        Ok(Value::Null)
    })?;
    let mut heard = list.is_empty();
    run.job.step(2);
    let shape = rows(&[("n", json!({ "type": "integer" })), ("risk", risk()), ("title", text()), ("problem", text()), ("advice", text()), ("if_ours", text()), ("if_theirs", text()), ("fresh", text()), ("if_fresh", text())]);
    let mut from = 0;
    while from < list.len() {
        let mut size = 0;
        let some: Vec<&Issue> = list[from..].iter().take(15).take_while(|i| {
            size += i.choices.iter().map(|c| c.x.chars().count()).sum::<usize>();
            size <= AT_ONCE
        }).collect();
        let n = some.len().max(1);
        let rows: Vec<Value> = list[from..from + n].iter().enumerate().map(|(k, i)| json!({ "n": from + k + 1, "place": i.place, "ours": short(&i.choices[0].x, AT_ONCE / 2), "theirs": short(&i.choices[1].x, AT_ONCE / 2) })).collect();
        match run.ask(DIFF, &run.with(json!({ "changes": rows })), &shape) {
            Ok(said) => {
                heard = true;
                for v in said["rows"].as_array().into_iter().flatten() {
                    let k = v["n"].as_u64().unwrap_or(0) as usize;
                    if k <= from || k > from + n {
                        continue;
                    }
                    let i = &mut list[k - 1];
                    i.risk = risk_of(v);
                    if !s(v, "title").is_empty() {
                        i.title = issues::title(&s(v, "title"));
                    }
                    (i.problem, i.advice) = (short(&s(v, "problem"), 1_000), short(&s(v, "advice"), 1_000));
                    (i.choices[0].about, i.choices[1].about) = (short(&s(v, "if_ours"), 500), short(&s(v, "if_theirs"), 500));
                    i.choices.truncate(2);
                    let base = if i.choices[1].x.is_empty() { &i.choices[0].x } else { &i.choices[1].x };
                    let fresh = same_mark(base, &s(v, "fresh"));
                    if !s(v, "fresh").is_empty() && i.choices.iter().all(|c| fold(&c.x) != fold(&fresh)) {
                        i.choices.push(Choice { key: "fresh".into(), x: fresh, about: short(&s(v, "if_fresh"), 500) });
                    }
                }
            }
            Err(e) if e.1 == "error.stopped" => return Err(e),
            Err(_) => {}
        }
        from += n;
    }
    run.job.step(4);
    run.job.app.write(|x| {
        for i in &list {
            // Judged already while the model was thinking: that stays.
            x.c.execute(
                "UPDATE issues SET risk = ?2, title = ?3, problem = ?4, advice = ?5, options = ?6 WHERE id = ?1 AND state = 'open'",
                (i.id, &i.risk, &i.title, &i.problem, &i.advice, json!({ "after": i.after, "head": i.head, "list": i.choices.iter().map(|c| json!({ "key": c.key, "x": c.x, "about": c.about })).collect::<Vec<_>>() }).to_string()),
            )?;
        }
        let summary = if list.is_empty() { x.t("srv2.sum.same", &[]) } else { x.t("srv2.sum.diff", &[("n", list.len().to_string())]) };
        x.c.execute("UPDATE reviews SET step = 'judge', summary = ?2, changed = ?3 WHERE id = ?1", (id, summary, x.now))?;
        Ok(Value::Null)
    })?;
    Ok((list.len(), heard))
}

fn work(job: &Job) -> Rpc {
    let id = job.input["id"].as_i64().unwrap_or(0);
    let mut r = None;
    job.app.read(|x| {
        r = Some(get(x, id)?);
        Ok(Value::Null)
    })?;
    let r = r.ok_or_else(|| user("error.gone"))?;
    let name = r.name.clone();
    let lang = lang_of(&r.doc.text());
    let tail = format!("- Write title, problem, advice, summary, roles, text and every if_ field in {}\n- Write new and fresh in {}, the language of the contract.", speak(&job.app.env().lang), lang_name(lang));
    let diff = s(&r.answers, "mode") == "diff";
    let mut run = Run { job, since: Instant::now(), r, tail };
    let out = if diff {
        run_diff(&mut run)
    } else {
        run_all(&mut run).and_then(|(found, gist)| {
            job.step(4);
            let mut n = 0;
            job.app.write(|x| {
                let now = get(x, id)?;
                let list: Vec<Issue> = merged(&now.doc, found).into_iter().filter(|i| i.old.is_empty() || !i.at(&now.doc).is_empty()).collect();
                x.c.execute("DELETE FROM issues WHERE review = ?1 AND state = 'open' AND by <> 'me'", [id])?;
                for mut i in list {
                    i.review = id;
                    issues::put(x, &i)?;
                    n += 1;
                }
                let end = if n == 0 { x.t("srv2.sum.none", &[]) } else { x.t("srv2.sum.found", &[("n", n.to_string())]) };
                x.c.execute("UPDATE reviews SET step = 'judge', summary = ?2, changed = ?3 WHERE id = ?1", (id, format!("{} {end}", short(&gist, 600)).trim(), x.now))?;
                Ok(Value::Null)
            })?;
            Ok((n, true))
        })
    };
    match out {
        Ok((n, heard)) => {
            let key = if n == 0 { "notice.review_none".into() } else { crate::alerts::by_count("notice.review_done", n) };
            job.app.host.notify(&key, json!({ "name": name, "n": n }));
            Ok(json!({ "n": n, "ai": heard }))
        }
        Err(e) => {
            if e.1 != "error.stopped" {
                job.app.host.notify("notice.review_fail", json!({ "name": name }));
            }
            Err(e)
        }
    }
}

fn running(x: &Cx, kind: &str, id: i64) -> Out<Option<i64>> {
    Ok(one(x.c, "SELECT id FROM jobs WHERE kind = ?1 AND ref = ?2 AND state = 'run' ORDER BY id DESC LIMIT 1", (kind, id), |r| r.get(0))?)
}

fn start_run(x: &Cx, id: i64) -> Rpc {
    let r = get(x, id)?;
    if let Some(job) = running(x, "reviews.run", id)? {
        return Ok(json!({ "job": job }));
    }
    if side_name(&r).is_empty() || !["all", "diff"].contains(&s(&r.answers, "mode").as_str()) {
        return Err(user("error.bad_value"));
    }
    if !readable(&r.doc.text()) {
        return Err(user(read::no_words(&r.doc.text())));
    }
    x.c.execute("UPDATE reviews SET step = 'run', summary = '', checks = 'null', changed = ?2 WHERE id = ?1", (id, x.now))?;
    Ok(json!({ "job": jobs::start(x, "reviews.run", Some(id), 5, json!({ "id": id }), work)? }))
}

// ---------- looking for what does not fit ----------
/// References to clauses that are not there, numbers that come twice or are left out, and holes.
pub fn by_rule(x: &Cx, d: &Doc) -> Vec<Value> {
    let (heads, names) = (heads(d), places(d));
    let mut out = vec![];
    let mut push = |text: String, block: usize, from: usize, to: usize| {
        let quote = doc::cut(&d.b[block].text(), from, to).to_string();
        out.push(json!({ "text": text, "by": "rule", "at": [{ "block": block, "from": from, "to": to }], "quote": quote, "place": names[block] }));
    };
    let mut told = BTreeSet::new();
    for (key, at, law) in refs(d) {
        if !law && !heads.is_empty() && !heads.iter().any(|h| h.1 == key) && told.insert((key.clone(), names[at.block].clone())) {
            let name = doc::cut(&d.b[at.block].text(), at.from, at.to).to_string();
            let here = if names[at.block].is_empty() { d.b[at.block].text().chars().take(12).collect() } else { names[at.block].clone() };
            push(x.t("srv2.check.missing", &[("place", here), ("ref", name)]), at.block, at.from, at.to);
        }
    }
    let whole = |n: usize| units(&d.b[n].text());
    for (n, h) in heads.iter().enumerate() {
        if heads[..n].iter().any(|p| p.1 == h.1) {
            push(x.t("srv2.check.twice", &[("ref", h.2.clone())]), h.0, 0, whole(h.0));
        }
        let number = |k: &str| k.parse::<u32>().ok();
        let before = heads[..n].iter().rev().find_map(|p| number(&p.1).map(|k| (k, p.2.clone())));
        if let (Some((a, from)), Some(b)) = (before, number(&h.1))
            && b > a + 1
        {
            push(x.t("srv2.check.jump", &[("from", from), ("to", h.2.clone())]), h.0, 0, whole(h.0));
        }
    }
    let mut seen = BTreeSet::new();
    for (_, _, at) in gaps(d) {
        if seen.insert(names[at.block].clone()) {
            let text = if names[at.block].is_empty() { x.t("srv2.check.gap_bare", &[]) } else { x.t("srv2.check.gap", &[("place", names[at.block].clone())]) };
            push(text, at.block, at.from, at.to);
        }
    }
    out
}

fn check(job: &Job) -> Rpc {
    let id = job.input["id"].as_i64().unwrap_or(0);
    let mut open = None;
    job.app.read(|x| {
        let r = get(x, id)?;
        open = Some((by_rule(x, &r.doc), r));
        Ok(Value::Null)
    })?;
    let (mut list, r) = open.ok_or_else(|| user("error.gone"))?;
    let d = &r.doc;
    let system = format!("{CHECK}\n- Write text in {}\n{DATA}", speak(&job.app.env().lang));
    let mut heard = true;
    for p in parts(d, AT_ONCE) {
        match job.model(&system, &json!({ "clauses": numbered(&p) }), &rows(&[("text", text()), ("quote", text())]), read::WAIT) {
            Ok(said) => {
                for v in said["rows"].as_array().into_iter().flatten().take(8) {
                    let at = find(d, &s(v, "quote"), "");
                    if let Some(first) = at.first().filter(|_| !s(v, "text").is_empty() && fold(&s(v, "quote")).chars().count() >= 4) {
                        list.push(json!({ "text": short(&s(v, "text"), 400), "by": "ai", "at": at, "quote": words_at(d, &at), "place": place(d, first.block) }));
                    }
                }
            }
            Err(e) if e.1 == "error.stopped" => return Err(e),
            Err(_) => heard = false,
        }
    }
    job.app.write(|x| {
        let checks = json!({ "rows": list, "ai": heard, "at": x.now });
        x.c.execute("UPDATE reviews SET checks = ?2, step = 'finish', changed = ?3 WHERE id = ?1", (id, checks.to_string(), x.now))?;
        Ok(view(x, id)?["checks"].clone())
    })
}

// ---------- the paper and its versions ----------
fn save_doc(x: &Cx, a: &Value) -> Rpc {
    let mut r = get(x, a["id"].as_i64().unwrap_or(0))?;
    if a["was"].as_i64() != Some(r.rev) {
        return Ok(json!({ "conflict": { "now": r.doc.text(), "rev": r.rev } }));
    }
    let d = clean(&a["doc"]);
    if d != r.doc {
        r.doc = d;
        r.rev = keep_doc(x, &r)?;
        x.c.execute("UPDATE reviews SET sample = 0, changed = ?2 WHERE id = ?1", (r.id, x.now))?;
    }
    let list: Vec<Value> = issues::of(x, r.id)?.iter().map(|i| i.view(x, &r.doc)).collect();
    Ok(json!({ "rev": r.rev, "issues": list }))
}

fn who(a: &Value, or: &str) -> Out<String> {
    match a["who"].as_str() {
        None => Ok(or.into()),
        Some(w) if ["", "us", "them"].contains(&w) => Ok(w.into()),
        _ => Err(user("error.bad_value")),
    }
}

fn memo(a: &Value) -> Out<String> {
    let m = s(a, "memo");
    if units(&m) > 1_000 { Err(user("error.too_long")) } else { Ok(m) }
}

fn tally(x: &Cx, id: i64) -> Out<(i64, i64)> {
    Ok((count(x.c, "SELECT count(*) FROM issues WHERE review = ?1", [id])?, count(x.c, "SELECT count(*) FROM issues WHERE review = ?1 AND state = 'done'", [id])?))
}

fn save(x: &Cx, a: &Value) -> Rpc {
    let r = get(x, a["id"].as_i64().unwrap_or(0))?;
    let (found, applied) = tally(x, r.id)?;
    let n = version(x, r.id, &named(&s(a, "name"))?, &who(a, "")?, &memo(a)?, &r.doc, found, applied, x.now)?;
    x.c.execute("UPDATE reviews SET dirty = 0, sample = 0, changed = ?2 WHERE id = ?1", (r.id, x.now))?;
    Ok(json!({ "n": n, "found": found, "applied": applied }))
}

/// What the other side sent becomes the paper from now on. Changes that were never saved are kept as a version of their own first.
fn take(x: &Cx, a: &Value) -> Rpc {
    let mut r = get(x, a["id"].as_i64().unwrap_or(0))?;
    let (file, d) = match a["up"].as_i64() {
        Some(up) => files::read_up(x, up)?,
        None => (String::new(), doc::plain(&s(a, "text"))),
    };
    if !readable(&d.text()) {
        return Err(user(read::no_words(&d.text())));
    }
    if fold(&d.text()) == fold(&r.doc.text()) {
        return Ok(json!({ "n": last_version(x, r.id)?, "same": true, "much": false }));
    }
    let much = diff::much(&r.doc, &d);
    if r.dirty {
        let (found, applied) = tally(x, r.id)?;
        version(x, r.id, &r.name, "us", &x.t("srv2.ours", &[]), &r.doc, found, applied, x.now)?;
    }
    let name = Some(s(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| if file.is_empty() { r.name.clone() } else { short(&stem(&file), NAME) });
    let n = version(x, r.id, &named(&name)?, &who(a, "them")?, &memo(a)?, &d, 0, 0, x.now)?;
    close_round(x, &mut r)?;
    r.answers["mode"] = json!(if much { "all" } else { "diff" });
    x.c.execute("UPDATE reviews SET doc = ?2, rev = rev + 1, dirty = 0, sample = 0, status = 'open' WHERE id = ?1", (r.id, d.json().to_string()))?;
    if r.parties.as_array().is_none_or(Vec::is_empty) {
        x.c.execute("UPDATE reviews SET parties = ?2 WHERE id = ?1", (r.id, parties(&d).to_string()))?;
    }
    save_answers(x, r.id, &r.answers, "mode")?;
    Ok(json!({ "n": n, "same": false, "much": much }))
}

/// A saved version. 0 is the paper as it is now.
fn doc_of(x: &Cx, r: &Review, n: i64) -> Out<Doc> {
    if n == 0 {
        return Ok(r.doc.clone());
    }
    one(x.c, "SELECT doc FROM versions WHERE review = ?1 AND n = ?2", (r.id, n), |r| r.get::<_, String>(0))?.map(|d| Doc::read(&d)).ok_or_else(|| user("error.gone"))
}

fn comments(x: &Cx, r: &Review) -> Out<Vec<(String, String)>> {
    let shown = |i: &Issue| (s(&i.view(x, &r.doc), "place"), i.comment.clone());
    let mut list: Vec<(usize, (String, String))> = issues::of(x, r.id)?.iter().filter(|i| !i.comment.is_empty()).map(|i| (i.at(&r.doc).first().map_or(usize::MAX, |a| a.block), shown(i))).collect();
    list.sort_by_key(|c| c.0);
    Ok(list.into_iter().map(|c| c.1).collect())
}

fn keep(x: &Cx, id: i64) -> Rpc {
    let r = get(x, id)?;
    let label = x.t("srv2.label", &[]);
    if let Some(c) = r.contract {
        files::add_doc(x, c, "text", &r.name, &label, &r.doc)?;
        return Ok(json!({ "contract": c }));
    }
    let c = contracts::add(x, &r.name, contracts::basic_folder(x)?, contracts::type_by_key(x, &r.topic)?, "busy")?;
    files::add_doc(x, c, "text", &r.name, &label, &r.doc)?;
    read::start_fill(x, c, "wait")?;
    x.c.execute("UPDATE reviews SET contract = ?2 WHERE id = ?1", (id, c))?;
    Ok(json!({ "contract": c }))
}

/// `docx` or `txt`: the paper as a file to take.
pub fn export(x: &Cx, name: &str, d: &Doc, notes: &[(String, String)], kind: &str) -> Rpc {
    let bytes = match kind {
        "docx" => docx::write(d, notes)?,
        "txt" => {
            let mut t = doc::txt(d);
            for (a, b) in notes {
                t.push_str(&if b.is_empty() { format!("\n{a}\n") } else if a.is_empty() { format!("- {b}\n") } else { format!("- {a}: {b}\n") });
            }
            t.into_bytes()
        }
        _ => return Err(user("error.bad_value")),
    };
    Ok(json!({ "files": [files::out(x, &format!("{name}.{kind}"), &bytes)?] }))
}

fn take_out(x: &Cx, a: &Value) -> Rpc {
    let r = get(x, a["id"].as_i64().unwrap_or(0))?;
    if let Some(n) = a["n"].as_i64().filter(|n| *n > 0) {
        return export(x, &format!("{}_v{n}", r.name), &doc_of(x, &r, n)?, &[], &s(a, "as"));
    }
    let mut notes = comments(x, &r)?;
    if !notes.is_empty() {
        notes.insert(0, (x.t("srv2.comments", &[]), String::new()));
    }
    export(x, &r.name, &r.doc, &notes, &s(a, "as"))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "reviews.list" => list(x),
        "reviews.start" => start(x, a),
        "reviews.get" => view(x, id),
        "reviews.answer" => answer(x, a),
        "reviews.set" => set(x, a),
        "reviews.run" => start_run(x, id),
        "reviews.restart" => restart(x, a),
        "reviews.doc" => save_doc(x, a),
        "reviews.check" => {
            get(x, id)?;
            let job = match running(x, "reviews.check", id)? {
                Some(job) => job,
                None => jobs::start(x, "reviews.check", Some(id), 1, json!({ "id": id }), check)?,
            };
            x.c.execute("UPDATE reviews SET step = 'check' WHERE id = ?1", [id])?;
            Ok(json!({ "job": job }))
        }
        "reviews.save" => save(x, a),
        "reviews.new" => take(x, a),
        "reviews.rename" => {
            let (r, new) = (get(x, id)?, named(&s(a, "name"))?);
            match a["n"].as_i64() {
                Some(n) => x.c.execute("UPDATE versions SET name = ?3 WHERE review = ?1 AND n = ?2", (r.id, n, new))?,
                None => x.c.execute("UPDATE reviews SET name = ?2, changed = ?3 WHERE id = ?1", (r.id, new, x.now))?,
            };
            Ok(json!({}))
        }
        "reviews.version" => {
            let n = a["n"].as_i64().unwrap_or(0);
            let row = |r: &rusqlite::Row<'_>| Ok(json!({ "n": n, "name": r.get::<_, String>(0)?, "who": r.get::<_, String>(1)?, "memo": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "doc": Doc::read(&r.get::<_, String>(4)?) }));
            one(x.c, "SELECT name, who, memo, at, doc FROM versions WHERE review = ?1 AND n = ?2", (id, n), row)?.ok_or_else(|| user("error.gone"))
        }
        "reviews.compare" => {
            let r = get(x, id)?;
            let of = |k: &str| doc_of(x, &r, a[k].as_i64().unwrap_or(0));
            Ok(diff::compare(&of("a")?, &of("b")?))
        }
        "reviews.comments" => {
            let list = comments(x, &get(x, id)?)?;
            let text = list.iter().map(|(p, c)| if p.is_empty() { c.clone() } else { format!("{p}: {c}") }).collect::<Vec<_>>().join("\n");
            Ok(json!({ "text": text, "n": list.len() }))
        }
        "reviews.keep" => keep(x, id),
        "reviews.export" => take_out(x, a),
        "reviews.delete" => {
            get(x, id)?;
            x.c.execute("UPDATE jobs SET state = 'stop' WHERE ref = ?1 AND kind LIKE 'reviews.%' AND state = 'run'", [id])?;
            x.c.execute("DELETE FROM chats WHERE kind = 'ask' AND json_extract(scope, '$.kind') = 'review' AND json_extract(scope, '$.id') = ?1", [id])?;
            x.c.execute("DELETE FROM reviews WHERE id = ?1", [id])?;
            Ok(json!({}))
        }
        _ => Err(user("error.failed")),
    }
}

/// One review of the sample. Everything in `spec` is already words, days and ids.
pub fn sample(x: &Cx, spec: &Value) -> Out<i64> {
    const DAY: i64 = 86_400_000;
    let form = s(spec, "form");
    let mut answers = spec["answers"].as_object().cloned().unwrap_or_default();
    let mut docs = vec![];
    for v in spec["versions"].as_array().into_iter().flatten() {
        answers.extend(v["answers"].as_object().cloned().unwrap_or_default());
        docs.push((v, forms::fill(x, &form, &Value::Object(answers.clone()))?));
    }
    if docs.is_empty() {
        return Err(user("error.bad_value"));
    }
    let said = json!({ "mode": spec["mode"], "side": spec["side"], "topics": spec["topics"], "notes": s(spec, "notes") });
    let last = &docs[docs.len() - 1].1;
    let ago = |v: &Value| x.now - v["ago"].as_i64().unwrap_or(0) * DAY;
    x.c.execute(
        "INSERT INTO reviews (name, status, contract, topic, step, answers, parties, doc, summary, changed, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1)",
        rusqlite::params![short(&s(spec, "name"), NAME), s(spec, "status"), spec["contract"].as_i64(), s(spec, "topic"), s(spec, "step"), said.to_string(), spec["parties"].to_string(), last.doc.json().to_string(), s(spec, "summary"), ago(spec)],
    )?;
    let id = x.c.last_insert_rowid();
    for (v, f) in &docs {
        let n = |k: &str| v[k].as_i64().unwrap_or(0);
        version(x, id, &short(&s(v, "name"), NAME), &s(v, "who"), &s(v, "memo"), &f.doc, n("found"), n("applied"), ago(v))?;
    }
    for i in spec["issues"].as_array().into_iter().flatten() {
        let (clause, para, kind) = (s(i, "clause"), s(i, "para"), s(i, "kind"));
        let spot = |f: &forms::Filled| {
            let own = f.spots.iter().filter(|p| p.0.split_once('.').is_some_and(|(c, q)| c == clause && (para.is_empty() || q == para))).map(|p| p.1);
            if para.is_empty() { own.max() } else { own.min() }
        };
        let block = spot(last).ok_or_else(|| user("error.bad_value"))?;
        let text = |f: &forms::Filled| spot(f).map(|n| f.doc.b[n].text()).unwrap_or_default();
        let theirs = text(last);
        let mine = docs.len().checked_sub(2).map(|n| text(&docs[n].1)).unwrap_or_default();
        let choices = i["options"].as_array().into_iter().flatten().map(|o| {
            let x = match (o["x"].as_str(), o["key"].as_str()) {
                (Some(x), _) => same_mark(&theirs, x),
                (_, Some("mine")) => mine.clone(),
                _ => theirs.clone(),
            };
            Choice { key: s(o, "key"), x, about: s(o, "about") }
        });
        let add = kind == "add";
        let new = s(i, "new");
        issues::put(x, &Issue {
            review: id,
            risk: risk_of(i),
            title: issues::title(&s(i, "title")),
            place: place(&last.doc, block),
            new: if add || new.is_empty() { new } else { same_mark(&theirs, &new) },
            old: if add { String::new() } else { theirs.clone() },
            after: if add { theirs.clone() } else { String::new() },
            kind: if kind.is_empty() { "change".into() } else { kind },
            choices: choices.collect(),
            problem: s(i, "problem"),
            advice: s(i, "advice"),
            ..Issue::default()
        })?;
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::read::tests::{answer, app, contract, wait};
    use std::sync::Arc;

    const NDA: &str = "비밀유지계약서\n주식회사 누리상사(이하 “갑”)와 주식회사 온빛바이오(이하 “을”)는 다음과 같이 계약한다.\n제1조 (목적)\n이 계약은 갑이 을에게 주는 정보를 지킨다.\n제2조 (비밀정보)\n① 비밀정보란 비밀임을 표시한 정보를 말한다.\n② 구두로 공개한 정보는 7일 안에 서면으로 특정한 경우에만 비밀정보로 본다.\n제3조 (제3자 제공)\n을은 비밀정보를 협력업체에 제공할 수 있다.\n제4조 (기간)\n의무는 계약이 끝난 뒤 1년 동안 존속한다.";

    fn go(app: &Arc<App>, name: &str, a: Value) -> Value {
        app.call(name, &a).unwrap_or_else(|e| panic!("{name}: {}", e.1))
    }
    fn why(app: &Arc<App>, name: &str, a: Value) -> String {
        app.call(name, &a).unwrap_err().1
    }
    fn begin(app: &Arc<App>, text: &str) -> i64 {
        go(app, "reviews.start", json!({ "name": "비밀유지", "text": text }))["id"].as_i64().unwrap()
    }
    fn answered(app: &Arc<App>, id: i64, mode: &str) -> Value {
        go(app, "reviews.answer", json!({ "id": id, "step": "mode", "value": mode }));
        go(app, "reviews.answer", json!({ "id": id, "step": "side", "value": "a" }));
        go(app, "reviews.answer", json!({ "id": id, "step": "topics", "value": ["tech", "nope"] }));
        let r = go(app, "reviews.answer", json!({ "id": id, "step": "notes", "value": "" }));
        assert_eq!((r["step"].clone(), r["topics"].clone()), (json!("run"), json!(["tech"])));
        wait(app, &go(app, "reviews.run", json!({ "id": id })))
    }
    fn issue(risk: &str, quote: &str, new: &str) -> Value {
        json!({ "place": "제9조", "quote": quote, "risk": risk, "title": "문제", "problem": "까닭", "advice": "협의", "new": new })
    }
    fn say(p: &Value) -> Result<Value, String> {
        let sys = p["system"].as_str().unwrap();
        Ok(if sys.starts_with("You are given") {
            json!({ "summary": "갑이 정보를 주는 계약이에요.", "roles": [{ "key": "a", "role": "정보를 주는 쪽" }, { "key": "z", "role": "없음" }] })
        } else if sys.contains("Find the passages") {
            json!({ "rows": [
                issue("mid", "7일 안에 서면으로 특정한", "30일 안에 서면으로 특정한"),
                issue("high", "② 구두로 공개한 정보는 7일 안에 서면으로 특정한 경우에만 비밀정보로 본다.", "① 구두로 공개한 정보는 30일 안에 서면으로 특정한 경우 비밀정보로 본다."),
                issue("high", "본문에 없는 지어낸 문장입니다.", "새 글"),
                issue("huge", "의무는 계약이 끝난 뒤 1년 동안 존속한다.", "의무는 계약이 끝난 뒤 3년 동안 존속한다."),
                issue("low", "을은 비밀정보를 협력업체에 제공할 수 있다.", "을은 비밀정보를 협력업체에 제공할 수 있다."),
            ] })
        } else if sys.contains("Find protections") {
            json!({ "rows": [
                { "head": "유출 통지", "risk": "mid", "title": "유출 통지가 없어요", "problem": "p", "advice": "a", "new": "③ 을은 유출을 알면 곧바로 갑에게 알린다." },
                { "head": "분쟁 해결", "risk": "low", "title": "분쟁 조항이 없어요", "problem": "p", "advice": "a", "new": "다툼은 갑의 주소지 법원에서 해결한다." },
            ] })
        } else if sys.starts_with("The other party") {
            json!({ "rows": [{ "n": 1, "risk": "high", "title": "기간이 줄었어요", "problem": "p", "advice": "a", "if_ours": "그대로예요", "if_theirs": "짧아져요", "fresh": "의무는 계약이 끝난 뒤 2년 동안 존속한다.", "if_fresh": "가운데예요" }, { "n": 99, "risk": "high" }] })
        } else if sys.starts_with("You rewrite") {
            json!({ "new": "구두로 공개한 정보는 14일 안에 서면으로 특정한 경우 비밀정보로 본다." })
        } else {
            json!({ "rows": [{ "text": "기간이 서로 달라요.", "quote": "의무는 계약이 끝난 뒤" }, { "text": "지어냄", "quote": "없는 문장이다 정말로" }] })
        })
    }

    #[test]
    fn asks_reviews_and_judges() {
        let app = app(say);
        let id = begin(&app, NDA);
        let r = go(&app, "reviews.get", json!({ "id": id }));
        assert_eq!((r["checks"].clone(), r["job"].clone()), (Value::Null, Value::Null));
        assert_eq!((r["topic"].clone(), r["step"].clone(), r["parties"][1]["name"].clone(), r["parties"][1]["role"].clone()), (json!("nda"), json!("mode"), json!("주식회사 온빛바이오"), json!("을")));
        assert_eq!(why(&app, "reviews.run", json!({ "id": id })), "error.bad_value");
        assert_eq!(why(&app, "reviews.answer", json!({ "id": id, "step": "side", "value": "a" })), "error.bad_value");
        assert_eq!(why(&app, "reviews.answer", json!({ "id": id, "step": "mode", "value": "diff" })), "error.bad_value");
        assert_eq!(answered(&app, id, "all")["state"], "ok");
        let r = go(&app, "reviews.get", json!({ "id": id }));
        assert_eq!((r["step"].clone(), r["parties"][0]["role"].clone()), (json!("judge"), json!("갑 · 정보를 주는 쪽")));
        let of = |r: &Value, k: &str| r["issues"].as_array().unwrap().iter().map(|i| i[k].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(of(&r, "risk"), ["high", "mid", "low", "ask"], "{}", r["issues"]);
        assert_eq!(of(&r, "place"), ["제2조 2항", "제4조 뒤", "제4조 뒤", "제4조"]);
        assert!(r["issues"][0]["new"].as_str().unwrap().starts_with("② 구두로") && r["summary"].as_str().unwrap().contains("4건"));
        let ids: Vec<i64> = r["issues"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect();

        let c = go(&app, "issues.confirm", json!({ "id": ids[0] }))["review"].clone();
        assert_eq!((c["issues"][0]["state"].clone(), c["issues"][0]["at"][0]["block"].clone(), c["dirty"].clone(), c["rev"].clone()), (json!("done"), json!(6), json!(true), json!(2)));
        let c = go(&app, "issues.confirm", json!({ "id": ids[1] }))["review"].clone();
        assert_eq!([11, 12].map(|n| c["doc"]["b"][n]["s"][0]["x"].clone()), ["제5조 (유출 통지)", "을은 유출을 알면 곧바로 갑에게 알린다."]);
        assert_eq!((&c["issues"][1]["place"], &c["issues"][1]["at"][0]["block"], &c["issues"][2]["head"], &c["issues"][2]["place"]), (&json!("제5조"), &json!(11), &json!("제6조 (분쟁 해결)"), &json!("제5조 뒤")));
        assert!(c["issues"][1]["judged"].as_i64().unwrap() >= c["issues"][0]["judged"].as_i64().unwrap() && c["issues"][2]["judged"] == 0);
        go(&app, "issues.note", json!({ "id": ids[0], "reason": "r" }));
        go(&app, "issues.note", json!({ "id": ids[0], "comment": "30일로 해 주세요", "was": "" }));
        assert_eq!(go(&app, "issues.note", json!({ "id": ids[0], "comment": "옛 글 위에 쓴 글", "was": "" })), json!({ "conflict": { "now": "30일로 해 주세요" } }));
        assert_eq!(go(&app, "reviews.comments", json!({ "id": id })), json!({ "text": "제2조 2항: 30일로 해 주세요", "n": 1 }));
        let f = go(&app, "reviews.export", json!({ "id": id, "as": "docx" }));
        let bytes = std::fs::read(app.env().data.join(f["files"][0].as_str().unwrap())).unwrap();
        assert!(docx::read(&bytes).unwrap().text().ends_with("제2조 2항  30일로 해 주세요"));
        let c = go(&app, "issues.reopen", json!({ "id": ids[0] }))["review"].clone();
        assert_eq!((c["issues"][0]["state"].clone(), c["issues"][0]["comment"].clone(), c["issues"][0]["reason"].clone()), (json!("open"), json!(""), json!("r")));
        assert!(c["doc"].to_string().contains("7일 안에") && c["doc"].to_string().contains("제5조 (유출 통지)"));
        go(&app, "issues.skip", json!({ "id": ids[0] }));
        go(&app, "issues.confirm", json!({ "id": ids[3] }));

        let k = wait(&app, &go(&app, "reviews.check", json!({ "id": id })));
        assert_eq!((k["result"]["ai"].clone(), k["result"]["rows"].as_array().unwrap().len(), k["result"]["rows"][0]["by"].clone()), (json!(true), 1, json!("ai")));
        assert_eq!(k["result"]["rows"][0].as_object().unwrap().len(), 4);
        assert_eq!(go(&app, "reviews.get", json!({ "id": id }))["step"], "finish");
        assert_eq!(go(&app, "reviews.save", json!({ "id": id, "name": "둘째", "who": "us", "memo": "" })), json!({ "n": 2, "found": 4, "applied": 2 }));
        assert_eq!(go(&app, "reviews.compare", json!({ "id": id, "a": 1, "b": 2 }))["count"], 3);
        assert_eq!(go(&app, "reviews.list", json!({}))["rows"][0]["left"], 1);
    }

    #[test]
    fn hands_do_it_when_the_model_does_not() {
        let app = app(|_| Err("off".into()));
        let id = begin(&app, NDA);
        let j = answered(&app, id, "all");
        assert_eq!((j["state"].clone(), j["error"].clone()), (json!("fail"), json!("error.no_ai")));
        let r = go(&app, "reviews.get", json!({ "id": id }));
        assert_eq!((r["step"].clone(), r["job"]["state"].clone()), (json!("run"), json!("fail")));
        let at = json!([{ "block": 10, "from": 14, "to": 16 }]);
        let i = go(&app, "issues.add", json!({ "review": id, "risk": "high", "title": "짧다", "problem": "", "old": "1년", "new": "5년", "at": at }))["id"].clone();
        let r = go(&app, "issues.confirm", json!({ "id": i }))["review"].clone();
        assert!(r["doc"].to_string().contains("5년 동안") && r["step"] == "judge" && r["issues"][0]["by"] == "me");
        // Words that were only pointed at stay when that is confirmed.
        let i = go(&app, "issues.add", json!({ "review": id, "risk": "ask", "title": "묻기", "problem": "", "old": "협력업체", "new": "", "at": [] }))["id"].clone();
        assert_eq!(go(&app, "issues.confirm", json!({ "id": i }))["review"]["doc"], r["doc"]);
        go(&app, "issues.reopen", json!({ "id": i }));
        assert_eq!(why(&app, "issues.add", json!({ "review": id, "risk": "high", "title": "x", "old": "없는 말", "new": "", "at": [] })), "error.gone");
        assert_eq!(why(&app, "issues.add", json!({ "review": id, "risk": "worst", "title": "x", "old": "1년", "new": "", "at": [] })), "error.bad_value");
        let k = wait(&app, &go(&app, "reviews.check", json!({ "id": id })));
        assert_eq!((k["state"].clone(), k["result"].clone()), (json!("ok"), json!({ "rows": [], "ai": false, "at": k["result"]["at"] })));
    }

    #[test]
    fn a_paper_edited_by_hand() {
        let app = app(say);
        let id = begin(&app, NDA);
        answered(&app, id, "all");
        let r = go(&app, "reviews.get", json!({ "id": id }));
        let i = r["issues"][3].clone();
        let mut d = r["doc"].clone();
        d["b"][10]["s"][0]["x"] = json!("의무는 바로 끝난다.");
        let out = go(&app, "reviews.doc", json!({ "id": id, "doc": d, "was": r["rev"] }));
        assert_eq!((out["rev"].clone(), out["issues"][3]["at"].clone()), (json!(2), json!([])));
        let c = go(&app, "reviews.doc", json!({ "id": id, "doc": d, "was": 1 }));
        assert_eq!(c["conflict"]["rev"], 2);
        assert_eq!(go(&app, "issues.confirm", json!({ "id": i["id"] })), json!({ "lost": true }));
        let r = go(&app, "issues.confirm", json!({ "id": i["id"], "here": { "block": 10 } }))["review"].clone();
        assert_eq!(r["doc"]["b"][11]["s"][0]["x"], i["new"]);
        let mut d = r["doc"].clone();
        d["b"][11]["s"][0]["x"] = json!("손으로 더 고쳤다.");
        go(&app, "reviews.doc", json!({ "id": id, "doc": d, "was": r["rev"] }));
        assert_eq!(why(&app, "issues.reopen", json!({ "id": i["id"] })), "error.touched");
    }

    #[test]
    fn what_comes_back_is_compared() {
        let app = app(say);
        let id = begin(&app, NDA);
        answered(&app, id, "all");
        let first = go(&app, "reviews.get", json!({ "id": id }))["issues"][3]["id"].clone();
        go(&app, "issues.confirm", json!({ "id": first }));
        assert_eq!(go(&app, "reviews.new", json!({ "id": id, "text": NDA.replace("1년 동안", "3년 동안"), "name": "x" }))["same"], true);
        let back = NDA.replace("제4조 (기간)\n의무는 계약이 끝난 뒤 1년 동안 존속한다.", "제4조 (기간)\n의무는 계약이 끝난 뒤 6개월 동안 존속한다.\n제5조 (비용)\n비용은 갑이 낸다.\n갑은 바로 낸다.").replace("\n② 구두로 공개한 정보는 7일 안에 서면으로 특정한 경우에만 비밀정보로 본다.", "");
        let n = go(&app, "reviews.new", json!({ "id": id, "text": back, "name": "상대 수정본", "who": "them", "memo": "" }));
        assert_eq!(n, json!({ "n": 3, "same": false, "much": false }));
        let r = go(&app, "reviews.get", json!({ "id": id }));
        assert_eq!((r["step"].clone(), r["mode"].clone(), r["side"].clone(), r["can_diff"].clone(), r["issues"].clone()), (json!("mode"), json!("diff"), json!("a"), json!(true), json!([])));
        assert_eq!(answered(&app, id, "diff")["result"], json!({ "n": 3, "ai": true }));
        let r = go(&app, "reviews.get", json!({ "id": id }));
        let l = r["issues"].as_array().unwrap();
        assert_eq!(l.iter().map(|i| (i["place"].as_str().unwrap(), i["options"].as_array().unwrap().len())).collect::<Vec<_>>(), [("제2조 1항 뒤", 3), ("제4조", 2), ("제5조", 2)], "{}", r["issues"]);
        let cut = l[0].clone();
        assert_eq!((cut["options"][1]["x"].clone(), cut["options"][0]["about"].clone(), cut["risk"].clone()), (json!(""), json!("그대로예요"), json!("high")));
        assert_eq!(why(&app, "issues.confirm", json!({ "id": cut["id"] })), "error.bad_value");
        let r = go(&app, "issues.confirm", json!({ "id": cut["id"], "choice": "mine" }))["review"].clone();
        assert!(r["doc"]["b"][6]["s"][0]["x"].as_str().unwrap().starts_with("② 구두로"));
        let r = go(&app, "issues.confirm", json!({ "id": l[1]["id"], "choice": "theirs" }))["review"].clone();
        assert!(r["doc"].to_string().contains("6개월"));
        let r = go(&app, "issues.confirm", json!({ "id": l[2]["id"], "choice": "mine" }))["review"].clone();
        assert!(!r["doc"].to_string().contains("비용은 갑이"), "{}", r["doc"]);
        let r = go(&app, "issues.reopen", json!({ "id": l[2]["id"] }))["review"].clone();
        assert!(r["doc"].to_string().contains("비용은 갑이") && r["issues"][2]["chosen"] == "");
        let w = go(&app, "issues.word", json!({ "id": l[2]["id"], "new": "비용은 반씩 낸다.", "choice": "fresh" }));
        assert_eq!(w["issue"]["options"][2]["x"], "비용은 반씩 낸다.");
        let r = go(&app, "issues.confirm", json!({ "id": l[2]["id"], "choice": "fresh" }))["review"].clone();
        assert!(r["doc"].to_string().contains("비용은 반씩") && !r["doc"].to_string().contains("바로 낸다"));
    }

    #[test]
    fn changes_stay_when_the_model_is_silent() {
        let app = app(|_| Err("off".into()));
        let id = begin(&app, NDA);
        go(&app, "reviews.new", json!({ "id": id, "text": NDA.replace("1년", "6개월"), "who": "them" }));
        let j = answered(&app, id, "diff");
        assert_eq!((j["state"].clone(), j["result"].clone()), (json!("ok"), json!({ "n": 1, "ai": false })));
        let r = go(&app, "reviews.get", json!({ "id": id }));
        let i = &r["issues"][0];
        assert_eq!((r["step"].clone(), i["risk"].clone(), i["title"].clone(), i["options"].as_array().unwrap().len()), (json!("judge"), json!("ask"), json!("제4조 문구가 바뀌었어요"), 2));
        assert_eq!(go(&app, "reviews.new", json!({ "id": id, "text": "전혀 다른 문서\n무엇도 같지 않은 글이며 조항도 없고 길이만 조금 길다.\n끝까지 다르다." }))["much"], true);
    }

    #[test]
    fn rewords_and_keeps_the_mark() {
        let app = app(say);
        let id = begin(&app, NDA);
        answered(&app, id, "all");
        let i = go(&app, "reviews.get", json!({ "id": id }))["issues"][0].clone();
        let j = wait(&app, &go(&app, "issues.reword", json!({ "id": i["id"], "say": "14일로" })));
        assert_eq!(j["result"]["now"], i["new"]);
        assert!(j["result"]["new"].as_str().unwrap().starts_with("② 구두로 공개한 정보는 14일"));
        let w = go(&app, "issues.word", json!({ "id": i["id"], "new": j["result"]["new"] }));
        assert_eq!(w["issue"]["diff"], diff::diff(i["old"].as_str().unwrap(), j["result"]["new"].as_str().unwrap()));
        assert_eq!(why(&app, "issues.reword", json!({ "id": i["id"], "say": " " })), "error.bad_value");
        answer(&app, |_| Ok(json!({ "new": "" })));
        assert_eq!(wait(&app, &go(&app, "issues.reword", json!({ "id": i["id"], "say": "14일로" })))["error"], "error.no_ai");
    }

    #[test]
    fn finds_by_rule_what_does_not_fit() {
        let app = app(say);
        app.read(|x| {
            let d = doc::plain("계약서\n제1조 (목적)\n제7조에 따르고 민법 제390조에 따른다.\n제3조 (대금)\n대금은 [   ]원이다.\n제3조 (기간)\n1년이다.");
            let rows = by_rule(x, &d);
            assert_eq!(rows.iter().map(|r| r["text"].as_str().unwrap()).collect::<Vec<_>>(), ["제1조에서 가리키는 제7조 조항이 없어요.", "제1조 다음이 제3조예요. 빠진 번호가 있어요.", "제3조 조항이 두 번 나와요.", "제3조에 아직 채우지 않은 빈칸이 있어요."]);
            assert!(by_rule(x, &doc::plain(NDA)).is_empty());
            Ok(Value::Null)
        })
        .unwrap();
    }

    #[test]
    fn goes_on_as_a_contract_and_is_deleted() {
        let app = app(|_| Err("off".into()));
        let own = contract(&app, "이어진 계약", NDA);
        let id = go(&app, "reviews.start", json!({ "contract": own }))["id"].clone();
        assert_eq!(go(&app, "reviews.keep", json!({ "id": id })), json!({ "contract": own }));
        assert_eq!(go(&app, "contracts.get", json!({ "id": own }))["files"].as_array().unwrap().len(), 2);
        let id = begin(&app, NDA);
        let c = go(&app, "reviews.keep", json!({ "id": id }))["contract"].clone();
        for _ in 0..200 {
            if go(&app, "contracts.get", json!({ "id": c }))["state"] == "wait" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(go(&app, "contracts.get", json!({ "id": c }))["state"], "wait");
        go(&app, "reviews.delete", json!({ "id": id }));
        assert_eq!(why(&app, "reviews.get", json!({ "id": id })), "error.gone");
        assert_eq!(why(&app, "reviews.start", json!({ "text": "짧다" })), "error.short_text");
        assert_eq!(why(&app, "reviews.export", json!({ "id": 1, "as": "pdf" })), "error.bad_value");
    }
}
