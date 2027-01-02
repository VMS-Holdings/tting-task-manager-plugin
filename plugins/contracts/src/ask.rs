//! Questions about contracts, answered with the clauses they rest on. Counting and adding up is done here, not by the model.
use crate::app::Cx;
use crate::contracts::{self, Contract};
use crate::db::{all, one};
use crate::doc::{Doc, clauses, find, fold, han, kana, place, short, units, words_at};
use crate::jobs::{self, Job};
use crate::read::{AT_ONCE, DATA, WAIT, speak};
use crate::rpc::{Out, Rpc, s, user};
use crate::{dates, fields, files, filter, review};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const ASKED: usize = 2_000;
/// Contracts read for one question.
const NEAR: usize = 20;

// ---------- chats ----------
pub fn say(x: &Cx, chat: i64, who: &str, text: &str, more: &Value) -> Out<()> {
    if one(x.c, "SELECT id FROM chats WHERE id = ?1", [chat], |r| r.get::<_, i64>(0))?.is_none() {
        return Err(user("error.gone"));
    }
    x.c.execute("INSERT INTO turns (chat, who, text, more, at) VALUES (?1, ?2, ?3, ?4, ?5)", (chat, who, text, more.to_string(), x.now))?;
    x.c.execute("UPDATE chats SET at = ?2 WHERE id = ?1", (chat, x.now))?;
    Ok(())
}

/// Puts what a person says into a chat, a new one when there is none. The same words again after a failure are not written twice.
pub fn open(x: &Cx, chat: Option<i64>, kind: &str, scope: &Value, text: &str) -> Out<i64> {
    let id = match chat {
        Some(id) => {
            one(x.c, "SELECT id FROM chats WHERE id = ?1 AND kind = ?2", (id, kind), |r| r.get::<_, i64>(0))?.ok_or_else(|| user("error.gone"))?;
            x.c.execute("UPDATE jobs SET state = 'stop' WHERE ref = ?1 AND kind IN ('ask', 'drafts.say') AND state = 'run'", [id])?;
            x.c.execute("UPDATE chats SET scope = ?2 WHERE id = ?1", (id, scope.to_string()))?;
            id
        }
        None => {
            let title = short(&text.split_whitespace().collect::<Vec<_>>().join(" "), 60);
            x.c.execute("INSERT INTO chats (kind, scope, title, at) VALUES (?1, ?2, ?3, ?4)", (kind, scope.to_string(), title, x.now))?;
            x.c.last_insert_rowid()
        }
    };
    let last = one(x.c, "SELECT who, text FROM turns WHERE chat = ?1 ORDER BY id DESC LIMIT 1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    if last != Some(("me".into(), text.into())) {
        say(x, id, "me", text, &json!({}))?;
    }
    Ok(id)
}

/// What was said last, for the model.
pub fn last_turns(x: &Cx, chat: i64, n: i64) -> Out<Vec<Value>> {
    let row = |r: &rusqlite::Row<'_>| {
        let (who, text, more): (String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let more: Value = serde_json::from_str(&more).unwrap_or_default();
        let mut out = json!({ "who": if who == "me" { "person" } else { "you" }, "text": short(&text, 4_000) });
        if more["ask"].is_array() {
            out["options"] = more["ask"].clone();
        }
        Ok(out)
    };
    let mut out = all(x.c, "SELECT who, text, more FROM turns WHERE chat = ?1 ORDER BY id DESC LIMIT ?2", (chat, n), row)?;
    out.reverse();
    Ok(out)
}

fn named(x: &Cx, scope: &Value) -> Value {
    let (kind, id) = (s(scope, "kind"), scope["id"].as_i64());
    let of = |sql: &str| one(x.c, sql, [id], |r| r.get::<_, String>(0)).ok().flatten().unwrap_or_default();
    let name = match kind.as_str() {
        "folder" => of("SELECT name FROM folders WHERE id = ?1"),
        "contract" => of("SELECT name FROM contracts WHERE id = ?1"),
        "review" => of("SELECT name FROM reviews WHERE id = ?1"),
        "all" => x.t("srv2.scope", &[]),
        _ => return json!({}),
    };
    json!({ "kind": kind, "id": id, "name": name })
}

fn chat_view(x: &Cx, id: i64) -> Rpc {
    let row = |r: &rusqlite::Row<'_>| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?));
    let (kind, title, scope, doc) = one(x.c, "SELECT kind, title, scope, doc FROM chats WHERE id = ?1", [id], row)?.ok_or_else(|| user("error.gone"))?;
    let turn = |r: &rusqlite::Row<'_>| {
        let more: String = r.get(4)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "more": serde_json::from_str::<Value>(&more).unwrap_or_default() }))
    };
    let mut turns = all(x.c, "SELECT id, who, text, at, more FROM turns WHERE chat = ?1 ORDER BY id", [id], turn)?;
    for c in turns.iter_mut().filter_map(|t| t.pointer_mut("/more/cites")?.as_array_mut()).flatten() {
        c["gone"] = json!(match c["contract"].as_i64() {
            Some(id) => one(x.c, "SELECT id FROM contracts WHERE id = ?1", [id], |r| r.get::<_, i64>(0))?.is_none(),
            None => false,
        });
    }
    let doc = Doc::read(&doc);
    let job = jobs::last(x.c, if kind == "draft" { "drafts.say" } else { "ask" }, id)?;
    let scope: Value = serde_json::from_str(&scope).unwrap_or_default();
    Ok(json!({ "id": id, "kind": kind, "title": title, "scope": named(x, &scope), "doc": if doc.b.is_empty() { Value::Null } else { doc.json() }, "job": job, "turns": turns }))
}

// ---------- finding what to read ----------
const TAILS: [&str; 22] = ["에서는", "에서", "으로", "에게", "부터", "까지", "이나", "은", "는", "이", "가", "을", "를", "의", "에", "로", "와", "과", "도", "만", "나", "랑"];

/// Words of a question worth looking for.
pub fn terms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut push = |w: String| {
        if w.chars().count() > 1 && !out.contains(&w) {
            out.push(w);
        }
    };
    for w in text.split(|c: char| !c.is_alphanumeric()) {
        let w = w.to_lowercase();
        let letters: Vec<char> = w.chars().collect();
        if letters.iter().any(|c| han(*c) || kana(*c)) {
            letters.windows(2).filter(|p| p.iter().any(|c| han(*c) || ('ァ'..='ヿ').contains(c))).for_each(|p| push(p.iter().collect()));
            continue;
        }
        if let Some(bare) = TAILS.iter().find_map(|t| w.strip_suffix(t)).filter(|b| b.chars().count() > 1 && b.chars().any(|c| ('가'..='힣').contains(&c))) {
            push(bare.to_string());
        }
        push(w);
    }
    out
}

struct Source {
    contract: Option<i64>,
    name: String,
    folder: Option<i64>,
    about: String,
    docs: Vec<(Option<i64>, Doc)>,
    values: Value,
}

impl Source {
    fn text(&self) -> String {
        self.docs.iter().map(|d| d.1.text()).collect::<Vec<_>>().join("\n").to_lowercase()
    }

    /// The clauses that speak of the question, in their order, as many as fit.
    fn clauses(&self, terms: &[String], max: usize) -> Vec<Value> {
        let mut all: Vec<(usize, usize, String, String)> = vec![];
        for (_, d) in &self.docs {
            for c in clauses(d) {
                let text = d.b[c.from..c.to].iter().map(|b| b.text()).filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("\n");
                let low = text.to_lowercase();
                let hits = terms.iter().map(|t| low.matches(t.as_str()).count().min(4)).sum();
                if !text.is_empty() {
                    all.push((all.len(), hits, c.place, text));
                }
            }
        }
        let size = |c: &(usize, usize, String, String)| c.3.chars().count() + c.2.chars().count();
        if all.iter().map(size).sum::<usize>() > max {
            all.sort_by_key(|c| (std::cmp::Reverse(c.1), c.0));
            let mut left = max;
            all.retain_mut(|c| {
                if left < 40 {
                    return false;
                }
                c.3 = short(&c.3, left);
                left = left.saturating_sub(size(c));
                true
            });
            all.sort_by_key(|c| c.0);
        }
        all.into_iter().map(|c| json!({ "place": c.2, "text": c.3 })).collect()
    }
}

fn source(x: &Cx, c: &Contract, folders: &BTreeMap<i64, String>, types: &BTreeMap<i64, String>) -> Out<Source> {
    let mut values = Map::new();
    for f in fields::of(x, c)? {
        if let Some(v) = c.vals.get(&f.key).filter(|v| !v.value.is_empty()) {
            values.insert(f.name, json!(if v.more["cur"].is_string() { format!("{} {}", v.value, s(&v.more, "cur")) } else { v.value.clone() }));
        }
    }
    let (folder, type_) = (folders.get(&c.folder).cloned().unwrap_or_default(), types.get(&c.type_).cloned().unwrap_or_default());
    let party = c.vals.get("party").map_or("", |v| &v.value);
    Ok(Source {
        contract: Some(c.id),
        name: c.name.clone(),
        folder: Some(c.folder),
        about: format!("{} {party} {folder} {type_}", c.name).to_lowercase(),
        docs: files::of(x, c.id)?.into_iter().filter(|f| !f.doc.b.is_empty()).map(|f| (Some(f.id), f.doc)).collect(),
        values: json!({ "folder": folder, "type": type_, "status": contracts::status(c, x.today), "values": values }),
    })
}

/// The closest ones to the question. Rare words count more, names more than the text.
fn nearest(all: Vec<Source>, terms: &[String]) -> Vec<Source> {
    if all.len() <= NEAR {
        return all;
    }
    let texts: Vec<String> = all.iter().map(Source::text).collect();
    let mut score = vec![0f64; all.len()];
    for t in terms {
        let hits: Vec<f64> = all.iter().zip(&texts).map(|(s, text)| if s.about.contains(t.as_str()) { 5.0 } else { 0.0 } + (text.matches(t.as_str()).count().min(5) as f64).sqrt()).collect();
        let with = hits.iter().filter(|h| **h > 0.0).count();
        if with > 0 {
            let rare = (1.0 + all.len() as f64 / with as f64).ln();
            score.iter_mut().zip(&hits).for_each(|(s, h)| *s += h * rare);
        }
    }
    let mut order: Vec<(f64, usize, Source)> = all.into_iter().enumerate().map(|(n, s)| (score[n], n, s)).collect();
    // The newest first among equals.
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
    order.truncate(NEAR);
    order.into_iter().map(|o| o.2).collect()
}

/// Amounts in hundredths by currency.
#[derive(Default)]
struct Sums(BTreeMap<String, i128>);
impl Sums {
    fn add(&mut self, c: &Contract) {
        if let Some(v) = c.vals.get("amount").filter(|v| !v.value.is_empty()) {
            let (whole, part) = v.value.split_once('.').unwrap_or((&v.value, ""));
            let part: String = part.chars().chain("00".chars()).take(2).collect();
            *self.0.entry(s(&v.more, "cur")).or_default() += whole.parse::<i128>().unwrap_or(0) * 100 + part.parse::<i128>().unwrap_or(0);
        }
    }
    fn told(&self) -> Value {
        self.0.iter().map(|(c, n)| json!(if n % 100 == 0 { format!("{} {c}", n / 100) } else { format!("{}.{:02} {c}", n / 100, n % 100) })).collect()
    }
}

/// Everything about the contracts that can be counted.
fn counted(x: &Cx, list: &[Contract], folders: &BTreeMap<i64, String>, types: &BTreeMap<i64, String>) -> Value {
    type Group = BTreeMap<String, (usize, Sums)>;
    let group = |key: &dyn Fn(&Contract) -> String| {
        let mut g = Group::new();
        for c in list {
            let k = key(c);
            if !k.is_empty() {
                let e = g.entry(k).or_default();
                e.0 += 1;
                e.1.add(c);
            }
        }
        g
    };
    let told = |g: Group, most: usize| -> Value {
        let mut rows: Vec<_> = g.into_iter().collect();
        if rows.len() > most {
            rows.sort_by_key(|r| std::cmp::Reverse(r.1.0));
            rows.truncate(most);
        }
        rows.into_iter().map(|(k, (n, s))| (k, json!({ "contracts": n, "sum": s.told() }))).collect::<Map<_, _>>().into()
    };
    let val = |c: &Contract, k: &str| c.vals.get(k).map(|v| v.value.clone()).unwrap_or_default();
    let month = |c: &Contract, k: &str| short(&val(c, k), 7);
    let mut sums = Sums::default();
    list.iter().for_each(|c| sums.add(c));
    let soon = |key: &str| {
        let mut rows: Vec<(i64, Value)> = list
            .iter()
            .filter(|c| !c.ended)
            .filter_map(|c| {
                let day = dates::parse(&val(c, key))?;
                let left = dates::left(x.today, day);
                (left >= 0).then(|| (left, json!({ "contract": c.name, "day": dates::iso(day), "days_left": left })))
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        rows.into_iter().take(30).map(|r| r.1).collect::<Value>()
    };
    let empty = |k: &str| list.iter().filter(|c| val(c, k).is_empty()).count();
    json!({
        "contracts": list.len(), "sum": sums.told(), "without_amount": empty("amount"), "without_end": empty("ends"),
        "renew_by_themselves": list.iter().filter(|c| val(c, "auto") == "1").count(),
        "by_status": told(group(&|c| contracts::status(c, x.today).into()), 9),
        "by_type": told(group(&|c| types.get(&c.type_).cloned().unwrap_or_default()), 60), "by_folder": told(group(&|c| folders.get(&c.folder).cloned().unwrap_or_default()), 60),
        "by_party": told(group(&|c| val(c, "party")), 40), "by_month_of_signing": told(group(&|c| month(c, "signed")), 36), "by_month_of_end": told(group(&|c| month(c, "ends")), 36),
        "ending_next": soon("ends"), "notice_next": soon("notice"),
    })
}

const ASK: &str = "You answer questions about a person's contracts from the material given.
Rules:
- Use only `contracts` and `counted`. Numbers of contracts, sums and days left come from `counted`; never count or add up yourself. When neither says it, say that it is not written there. Never guess.
- answer: short and direct. First the answer, then what is needed to understand it. With several contracts, group by the other party: one line each, starting with `- **name of the party**: `. Use only `**bold**` and lines starting with `- `. No headings, no tables, no ids.
- cites: the passages the answer rests on, most important first, at most 8. contract: its id. quote: 1 sentence or less, copied letter by letter from one `text` of that contract. Give none for what comes from `counted`.
- Do not tell the person what is legal or illegal; say what the contract says.";

struct Material {
    sources: Vec<Source>,
    of: usize,
    counted: Value,
}

fn gather(x: &Cx, scope: &Value, terms: &[String]) -> Out<Material> {
    let id = scope["id"].as_i64();
    if s(scope, "kind") == "review" {
        let r = review::get(x, id.unwrap_or(0))?;
        let about = r.name.to_lowercase();
        let mine = Source { contract: r.contract, name: r.name, folder: None, about, docs: vec![(None, r.doc)], values: json!({ "parties": r.parties, "our_side": r.answers["side"] }) };
        return Ok(Material { sources: vec![mine], of: 1, counted: Value::Null });
    }
    let named = |sql: &str| -> Out<BTreeMap<i64, String>> { Ok(all(x.c, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect()) };
    let (folders, types) = (named("SELECT id, name FROM folders")?, named("SELECT id, name FROM types")?);
    if s(scope, "kind") == "contract" {
        let c = contracts::get(x, id.unwrap_or(0))?;
        let days = ["ends", "notice"].iter().filter_map(|k| Some((format!("days_until_{k}"), json!(dates::left(x.today, dates::parse(&c.vals.get(*k)?.value)?))))).collect::<Map<_, _>>();
        return Ok(Material { sources: vec![source(x, &c, &folders, &types)?], of: 1, counted: days.into() });
    }
    let folder = if s(scope, "kind") == "folder" { id } else { None };
    let list: Vec<Contract> = contracts::all(x)?.into_iter().filter(|c| (c.state == "ok" || c.state == "wait") && filter::in_folder(x, folder, c)).collect();
    let counted = counted(x, &list, &folders, &types);
    let all = list.iter().map(|c| source(x, c, &folders, &types)).collect::<Out<Vec<_>>>()?;
    Ok(Material { of: all.len(), sources: nearest(all, terms), counted })
}

/// Only `**bold**` and `- ` lists stay.
fn plain_marks(text: &str) -> String {
    let line = |l: &str| {
        let t = l.trim_start_matches('#').trim();
        match ["* ", "• ", "· "].iter().find_map(|m| t.strip_prefix(m)) {
            Some(rest) => format!("- {rest}"),
            None => t.replace('`', ""),
        }
    };
    let mut out: Vec<String> = vec![];
    for l in text.lines().map(line) {
        if !(l.is_empty() && out.last().is_none_or(String::is_empty)) {
            out.push(l);
        }
    }
    out.join("\n").trim().into()
}

fn work(job: &Job) -> Rpc {
    let chat = job.input["chat"].as_i64().unwrap_or(0);
    let scope = &job.input["scope"];
    let (mut turns, mut set) = (vec![], None);
    job.app.read(|x| {
        turns = last_turns(x, chat, 7)?;
        let words: Vec<String> = turns.iter().rev().filter(|t| t["who"] == "person").take(2).map(|t| s(t, "text")).collect();
        let list = terms(&words.join(" "));
        set = Some((gather(x, scope, &list)?, list, dates::iso(x.today)));
        Ok(Value::Null)
    })?;
    let (m, list, today) = set.ok_or_else(|| user("error.failed"))?;
    let each = AT_ONCE / m.sources.len().max(1);
    let shown: Vec<Value> = m.sources.iter().enumerate().map(|(n, s)| json!({ "id": n + 1, "name": s.name, "register": s.values, "clauses": s.clauses(&list, each) })).collect();
    let question = turns.pop().map(|t| s(&t, "text")).unwrap_or_default();
    let input = json!({ "question": question, "before": turns, "today": today, "counted": m.counted, "contracts": shown });
    let cite = json!({ "type": "object", "properties": { "contract": { "type": "integer" }, "quote": { "type": "string" } }, "required": ["contract", "quote"], "additionalProperties": false });
    let shape = json!({ "type": "object", "properties": { "answer": { "type": "string" }, "cites": { "type": "array", "items": cite } }, "required": ["answer", "cites"], "additionalProperties": false });
    let said = job.model(&format!("{ASK}\n- Answer in {}\n{DATA}", speak(&job.app.env().lang)), &input, &shape, WAIT)?;
    let text = short(&plain_marks(&s(&said, "answer")), 6_000);
    if text.is_empty() {
        return Err(user("error.no_ai"));
    }
    let mut cites: Vec<Value> = vec![];
    for c in said["cites"].as_array().into_iter().flatten() {
        // Only contracts it was given, and only words that are in them.
        let Some(src) = c["contract"].as_u64().and_then(|n| m.sources.get((n as usize).checked_sub(1)?)) else { continue };
        let quote = s(c, "quote");
        let hit = src.docs.iter().filter(|_| fold(&quote).chars().count() > 3).find_map(|(file, d)| {
            let at = find(d, &quote, "");
            at.first().map(|a| (*file, place(d, a.block), words_at(d, &at)))
        });
        if let Some((file, place, quote)) = hit {
            let one = json!({ "contract": src.contract, "name": src.name, "folder": src.folder, "place": place, "quote": short(&quote, 500), "file": file, "gone": false });
            if cites.len() < 8 && !cites.contains(&one) {
                cites.push(one);
            }
        }
    }
    job.app.write(|x| {
        say(x, chat, "ai", &text, &json!({ "read": m.sources.len(), "of": m.of, "cites": cites }))?;
        Ok(Value::Null)
    })?;
    Ok(json!({ "chat": chat }))
}

fn start(x: &Cx, a: &Value) -> Rpc {
    let text = s(a, "text");
    if text.is_empty() {
        return Err(user("error.bad_value"));
    }
    if units(&text) > ASKED {
        return Err(user("error.too_long"));
    }
    let (kind, id) = (s(&a["scope"], "kind"), a["scope"]["id"].as_i64());
    match (kind.as_str(), id) {
        ("all", _) => {}
        ("folder", Some(id)) => _ = fields::folder(x, id)?,
        ("contract", Some(id)) => _ = contracts::get(x, id)?,
        ("review", Some(id)) => _ = review::get(x, id)?,
        _ => return Err(user("error.bad_value")),
    }
    let scope = json!({ "kind": kind, "id": if kind == "all" { None } else { id } });
    let chat = open(x, a["chat"].as_i64(), "ask", &scope, &text)?;
    let job = jobs::start(x, "ask", Some(chat), 1, json!({ "chat": chat, "scope": scope }), work)?;
    Ok(json!({ "chat": chat, "job": job }))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "ask" => start(x, a),
        "chats.list" => {
            let row = |r: &rusqlite::Row<'_>| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?));
            let kind = if s(a, "kind") == "draft" { "draft" } else { "ask" };
            let rows = all(x.c, "SELECT id, title, at, scope FROM chats WHERE kind = ?1 ORDER BY at DESC, id DESC LIMIT 200", [kind], row)?;
            Ok(json!({ "rows": rows.into_iter().map(|(id, title, at, scope)| json!({ "id": id, "title": title, "at": at, "scope": named(x, &serde_json::from_str(&scope).unwrap_or_default()) })).collect::<Vec<_>>() }))
        }
        "chats.get" => chat_view(x, id),
        "chats.delete" => {
            x.c.execute("UPDATE jobs SET state = 'stop' WHERE ref = ?1 AND kind IN ('ask', 'drafts.say') AND state = 'run'", [id])?;
            if x.c.execute("DELETE FROM chats WHERE id = ?1", [id])? == 0 {
                return Err(user("error.gone"));
            }
            Ok(json!({}))
        }
        _ => Err(user("error.failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::read::tests::{PAPER, answer, app, contract, wait};
    use std::sync::Arc;

    fn go(app: &Arc<App>, name: &str, a: Value) -> Value {
        app.call(name, &a).unwrap_or_else(|e| panic!("{name}: {}", e.1))
    }
    fn input(p: &Value) -> Value {
        serde_json::from_str(p["input"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn answers_rest_on_words_of_the_contracts_given() {
        let app = app(|p| {
            let i = input(p);
            assert_eq!(i["contracts"].as_array().unwrap().len(), 2);
            assert_eq!((i["counted"]["contracts"].clone(), i["counted"]["sum"].clone()), (json!(2), json!(["36000000 KRW"])));
            Ok(json!({ "answer": "## 위약금\n* **새벽소프트**: 10%", "cites": [{ "contract": 1, "quote": "남은 이용료의 10%를" }, { "contract": 1, "quote": "지어낸 문구" }, { "contract": 9, "quote": "남은 이용료의 10%를" }] }))
        });
        let (a, b) = (contract(&app, "클라우드", PAPER), contract(&app, "둘째", PAPER));
        for (id, v) in [(a, "24000000"), (b, "12000000")] {
            go(&app, "contracts.set", json!({ "id": id, "key": "amount", "value": v, "was": "", "cur": "KRW" }));
        }
        let out = go(&app, "ask", json!({ "scope": { "kind": "all" }, "text": "위약금 조건을 정리해 줘" }));
        assert_eq!(wait(&app, &out)["result"], json!({ "chat": out["chat"] }));
        let c = go(&app, "chats.get", json!({ "id": out["chat"] }));
        let t = &c["turns"][1];
        assert_eq!((t["text"].clone(), t["more"]["read"].clone(), t["more"]["of"].clone()), (json!("위약금\n- **새벽소프트**: 10%"), json!(2), json!(2)));
        assert_eq!(t["more"]["cites"].as_array().unwrap().len(), 1);
        assert_eq!((t["more"]["cites"][0]["place"].clone(), t["more"]["cites"][0]["contract"].clone(), c["scope"]["name"].clone()), (json!("제3조"), json!(a), json!("모든 계약")));
        go(&app, "contracts.delete", json!({ "ids": [a] }));
        assert_eq!(go(&app, "chats.get", json!({ "id": out["chat"] }))["turns"][1]["more"]["cites"][0]["gone"], true);
        go(&app, "chats.delete", json!({ "id": out["chat"] }));
        assert_eq!(app.call("chats.get", &json!({ "id": out["chat"] })).unwrap_err().1, "error.gone");
    }

    #[test]
    fn the_question_stays_when_nobody_answers() {
        let app = app(|_| Err("off".into()));
        let id = contract(&app, "클라우드", PAPER);
        let ask = json!({ "scope": { "kind": "contract", "id": id }, "text": "언제 끝나?" });
        let out = go(&app, "ask", ask.clone());
        assert_eq!(wait(&app, &out)["error"], "error.no_ai");
        let mut again = ask;
        again["chat"] = out["chat"].clone();
        answer(&app, |p| {
            assert_eq!(input(p)["question"], "언제 끝나?");
            Ok(json!({ "answer": "2027년 1월 4일이에요.", "cites": [{ "contract": 1, "quote": "2027년 1월 4일까지로 한다" }] }))
        });
        wait(&app, &go(&app, "ask", again));
        let c = go(&app, "chats.get", json!({ "id": out["chat"] }));
        assert_eq!((c["turns"].as_array().unwrap().len(), c["turns"][1]["more"]["cites"][0]["place"].clone()), (2, json!("제2조 1항")));
        for bad in [json!({ "scope": { "kind": "all" }, "text": " " }), json!({ "scope": { "kind": "folder" }, "text": "a" }), json!({ "scope": { "kind": "x", "id": 1 }, "text": "a" })] {
            assert_eq!(app.call("ask", &bad).unwrap_err().1, "error.bad_value");
        }
    }

    #[test]
    fn reads_the_twenty_closest() {
        let app = app(|p| {
            let i = input(p);
            let names: Vec<&str> = i["contracts"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
            assert!(names.len() == 20 && names[0] == "특별한 계약", "{names:?}");
            assert!(p["input"].as_str().unwrap().chars().count() < AT_ONCE + 40_000);
            Ok(json!({ "answer": "네", "cites": [] }))
        });
        let long = format!("{PAPER}\n{}", (4..30).map(|n| format!("제{n}조 (기타)\n{}", "여러 가지 내용을 정한다. ".repeat(30))).collect::<Vec<_>>().join("\n"));
        contract(&app, "특별한 계약", &format!("{long}\n제30조 (잠수함)\n잠수함은 갑이 고친다."));
        for n in 0..24 {
            contract(&app, &format!("보통 계약 {n}"), &long);
        }
        let out = go(&app, "ask", json!({ "scope": { "kind": "all" }, "text": "잠수함은 누가 고쳐?" }));
        assert_eq!(wait(&app, &out)["state"], "ok");
        let t = go(&app, "chats.get", json!({ "id": out["chat"] }))["turns"][1]["more"].clone();
        assert_eq!((t["read"].clone(), t["of"].clone()), (json!(20), json!(25)));
    }

    #[test]
    fn finds_words_to_look_for() {
        assert_eq!(terms("위약금을 알려 줘"), ["위약금", "위약금을", "알려"]);
        assert_eq!(terms("違約金は？"), ["違約", "約金", "金は"]);
        assert_eq!(terms("What is the Penalty?"), ["what", "is", "the", "penalty"]);
    }
}
