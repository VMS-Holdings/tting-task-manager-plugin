//! What a review points at: where it stands now, what is put in its place, and the way back.
use crate::app::Cx;
use crate::db::{all, one};
use crate::diff::diff;
use crate::doc::{self, At, Block, Doc, Undo, find, fold, place, places, short, units, words_at};
use crate::jobs::{self, Job};
use crate::read::{DATA, WAIT, lang_name};
use crate::review::{self, Review};
use crate::rpc::{Out, Rpc, s, user};
use rusqlite::Row;
use serde_json::{Value, json};

pub const RISKS: [&str; 4] = ["high", "mid", "low", "ask"];
const TITLE: usize = 80;
const NOTE: usize = 1_000;
const WORDS: usize = 12_000;

/// One of the texts to choose from when the other side changed something.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// mine, theirs, fresh
    pub key: String,
    pub x: String,
    /// What follows when it is taken.
    pub about: String,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub id: i64,
    pub review: i64,
    pub risk: String,
    pub title: String,
    pub place: String,
    /// change, add, pick
    pub kind: String,
    pub old: String,
    pub new: String,
    pub choices: Vec<Choice>,
    /// The paragraph new words go after.
    pub after: String,
    /// The title of a clause that is not there at all. It goes in as the last one, with the next number.
    pub head: String,
    pub chosen: String,
    pub problem: String,
    pub advice: String,
    /// open, done, skip
    pub state: String,
    pub reason: String,
    pub comment: String,
    pub undo: Option<Undo>,
    /// When it was decided.
    pub judged: i64,
    pub by: String,
}

impl Default for Issue {
    fn default() -> Self {
        let e = String::new;
        Issue {
            id: 0, review: 0, risk: "ask".into(), title: e(), place: e(), kind: "change".into(), old: e(), new: e(), choices: vec![], after: e(), head: e(), chosen: e(), problem: e(), advice: e(),
            state: "open".into(), reason: e(), comment: e(), undo: None, judged: 0, by: "ai".into(),
        }
    }
}

const COLS: &str = "SELECT id, review, risk, title, place, kind, old, new, options, chosen, problem, advice, state, reason, comment, undo, by, judged FROM issues";

fn read(r: &Row<'_>) -> rusqlite::Result<Issue> {
    let options: Value = serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default();
    let choices = options["list"].as_array().into_iter().flatten().map(|o| Choice { key: s(o, "key"), x: o["x"].as_str().unwrap_or_default().into(), about: s(o, "about") }).collect();
    Ok(Issue {
        id: r.get(0)?, review: r.get(1)?, risk: r.get(2)?, title: r.get(3)?, place: r.get(4)?, kind: r.get(5)?, old: r.get(6)?, new: r.get(7)?, choices,
        after: options["after"].as_str().unwrap_or_default().into(), head: s(&options, "head"), chosen: r.get(9)?, problem: r.get(10)?, advice: r.get(11)?, state: r.get(12)?, reason: r.get(13)?, comment: r.get(14)?,
        undo: serde_json::from_str(&r.get::<_, String>(15)?).unwrap_or_default(), by: r.get(16)?, judged: r.get(17)?,
    })
}

/// The most serious first.
pub fn of(x: &Cx, review: i64) -> Out<Vec<Issue>> {
    let mut out = all(x.c, &format!("{COLS} WHERE review = ?1 ORDER BY ord, id"), [review], read)?;
    out.sort_by_key(|i| RISKS.iter().position(|r| *r == i.risk));
    Ok(out)
}

pub fn get(x: &Cx, id: i64) -> Out<Issue> {
    one(x.c, &format!("{COLS} WHERE id = ?1"), [id], read)?.ok_or_else(|| user("error.gone"))
}

pub fn put(x: &Cx, i: &Issue) -> Out<i64> {
    let options = json!({ "after": i.after, "head": i.head, "list": i.choices.iter().map(|c| json!({ "key": c.key, "x": c.x, "about": c.about })).collect::<Vec<_>>() }).to_string();
    let undo = serde_json::to_string(&i.undo).unwrap_or_default();
    if i.id == 0 {
        x.c.execute(
            "INSERT INTO issues (review, ord, risk, title, place, kind, old, new, options, chosen, problem, advice, state, reason, comment, undo, by)
             VALUES (?1, (SELECT ifnull(max(ord), 0) + 1 FROM issues WHERE review = ?1), ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![i.review, i.risk, i.title, i.place, i.kind, i.old, i.new, options, i.chosen, i.problem, i.advice, i.state, i.reason, i.comment, undo, i.by],
        )?;
        return Ok(x.c.last_insert_rowid());
    }
    x.c.execute(
        "UPDATE issues SET new = ?2, options = ?3, chosen = ?4, state = ?5, reason = ?6, comment = ?7, undo = ?8, judged = ?9, place = ?10 WHERE id = ?1",
        (i.id, &i.new, options, &i.chosen, &i.state, &i.reason, &i.comment, undo, i.judged, &i.place),
    )?;
    Ok(i.id)
}

impl Issue {
    fn choice(&self, key: &str) -> Option<&Choice> {
        self.choices.iter().find(|c| c.key == key)
    }

    /// New words go in after a paragraph, nothing is replaced.
    fn adds(&self) -> bool {
        self.old.is_empty()
    }

    /// A clause of its own, not words after a paragraph.
    fn whole(&self) -> bool {
        self.kind == "add" && self.after.is_empty()
    }

    /// The paragraph new words go after: the one remembered, else the last of all clauses.
    fn anchor(&self, d: &Doc) -> Vec<At> {
        let whole = |n: usize| vec![At { block: n, from: 0, to: units(&d.b[n].text()) }];
        let names = places(d);
        let same: Vec<usize> = d.b.iter().enumerate().filter(|(_, b)| !self.after.is_empty() && fold(&b.text()) == fold(&self.after)).map(|(n, _)| n).collect();
        if let Some(n) = same.iter().find(|n| names[**n] == self.place).or(same.first()) {
            return whole(*n);
        }
        doc::tail(d).map(whole).unwrap_or_default()
    }

    pub fn at(&self, d: &Doc) -> Vec<At> {
        if self.state == "done" && !self.new.is_empty() {
            let mut at = find(d, &self.new, &self.place);
            if let Some(n) = at.first().and_then(|a| a.block.checked_sub(1)).filter(|n| !self.head.is_empty() && d.b[*n].text().contains(&self.head)) {
                at.insert(0, At { block: n, from: 0, to: units(&d.b[n].text()) });
            }
            return at;
        }
        if self.adds() { self.anchor(d) } else { find(d, &self.old, &self.place) }
    }

    pub fn view(&self, x: &Cx, d: &Doc) -> Value {
        let at = self.at(d);
        let now = at.first().map(|a| place(d, a.block)).filter(|p| !p.is_empty()).unwrap_or_else(|| self.place.clone());
        let shown = if self.adds() && self.state != "done" && !now.is_empty() { x.t("srv2.after", &[("place", if self.after.is_empty() { clause(&now) } else { now })]) } else { now };
        let mine = self.choice("mine").map_or("", |c| &c.x);
        let options: Vec<Value> = self.choices.iter().map(|c| json!({ "key": c.key, "x": c.x, "about": c.about, "diff": diff(mine, &c.x) })).collect();
        let change = if self.kind == "pick" {
            diff(mine, self.choice(if self.chosen.is_empty() { "theirs" } else { &self.chosen }).map_or("", |c| &c.x))
        } else if self.new.is_empty() {
            json!([])
        } else {
            diff(&self.old, &self.new)
        };
        let head = match at.first() {
            _ if !self.whole() => String::new(),
            Some(a) if self.state == "done" => Some(d.b[a.block].text()).filter(|t| !self.head.is_empty() && t.contains(&self.head)).unwrap_or_default(),
            _ => doc::new_head(d, &self.head),
        };
        json!({ "head": head, "id": self.id, "risk": self.risk, "title": self.title, "place": shown, "kind": self.kind, "old": self.old, "new": self.new, "diff": change, "options": options, "chosen": self.chosen,
            "problem": self.problem, "advice": self.advice, "state": self.state, "reason": self.reason, "comment": self.comment, "by": self.by, "judged": self.judged, "at": at })
    }
}

/// `제2조` of `제2조 2항`, `Article 2` of `Article 2(1)`.
pub fn clause(place: &str) -> String {
    if place.starts_with(['제', '第']) {
        return place.split(' ').next().unwrap_or_default().into();
    }
    match place.split_once('.') {
        Some((n, _)) if n.chars().all(|c| c.is_ascii_digit()) => format!("{n}."),
        _ => place.split('(').next().unwrap_or_default().into(),
    }
}

/// The mark of a paragraph: `①`, `2.1`, `(3)`, `1.`.
pub fn mark(text: &str) -> &str {
    let t = text.trim_start();
    let first = t.chars().next().unwrap_or(' ');
    let len = if ('①'..='⑳').contains(&first) {
        first.len_utf8()
    } else if first == '(' || first == '（' {
        t.find([')', '）']).filter(|n| *n <= 6 && t[first.len_utf8()..*n].chars().all(|c| c.is_ascii_digit())).map_or(0, |n| n + t[n..].chars().next().map_or(1, char::len_utf8))
    } else {
        let n = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
        if first.is_ascii_digit() && n <= 6 && t[..n].contains('.') && t[n..].starts_with(char::is_whitespace) { n } else { 0 }
    };
    &t[..len]
}

/// Gives `new` the mark that `old` has, and takes away one that `old` has not.
pub fn same_mark(old: &str, new: &str) -> String {
    let (a, b) = (mark(old), mark(new));
    let bare = new.trim_start()[b.len()..].trim_start();
    if bare.is_empty() {
        String::new()
    } else if a == b {
        new.trim().into()
    } else if a.is_empty() {
        if b.starts_with(|c| ('①'..='⑳').contains(&c)) { bare.into() } else { new.trim().into() }
    } else {
        format!("{a} {bare}")
    }
}

/// The mark after the last one of a clause, when its paragraphs are counted.
fn next_mark(d: &Doc, block: usize, text: &str) -> String {
    let last = d.b.get(block).map(Block::text).unwrap_or_default();
    let m = mark(&last);
    let name = clause(&place(d, block));
    let ends = places(d).iter().skip(block + 1).all(|p| clause(p) != name);
    if m.is_empty() || !mark(text).is_empty() || !ends {
        return text.into();
    }
    let first = m.chars().next().unwrap_or(' ');
    let next = if ('①'..='⑲').contains(&first) {
        char::from_u32(first as u32 + 1).map(String::from)
    } else {
        let inner = m.trim_matches(['(', ')', '（', '）', '.']);
        let (head, n) = inner.rsplit_once('.').map_or(("", inner), |(h, n)| (h, n));
        n.parse::<u32>().ok().map(|k| {
            let up = if head.is_empty() { (k + 1).to_string() } else { format!("{head}.{}", k + 1) };
            m.replace(inner, &up)
        })
    };
    next.map_or_else(|| text.into(), |n| format!("{n} {text}"))
}

fn owned(x: &Cx, id: i64) -> Out<(Issue, Review)> {
    let i = get(x, id)?;
    let r = review::get(x, i.review)?;
    Ok((i, r))
}

fn confirm(x: &Cx, a: &Value) -> Rpc {
    let (mut i, mut r) = owned(x, a["id"].as_i64().unwrap_or(0))?;
    if i.state == "done" {
        return Ok(json!({ "review": review::view(x, r.id)? }));
    }
    let words = if i.kind == "pick" {
        let key = Some(s(a, "choice")).filter(|c| !c.is_empty()).unwrap_or_else(|| i.chosen.clone());
        let c = i.choice(&key).cloned().ok_or_else(|| user("error.bad_value"))?;
        i.chosen = key;
        c.x
    } else {
        i.new.clone()
    };
    let here = a["here"]["block"].as_u64().map(|b| b as usize);
    // Nothing to put in: the words stay, only the judgement is kept.
    let stays = if i.kind == "pick" { fold(&words) == fold(&i.old) } else { words.trim().is_empty() };
    i.undo = None;
    if !stays {
        let done = if let Some(block) = here {
            Some(doc::insert(&mut r.doc, block, &words))
        } else if i.whole() {
            doc::add_clause(&mut r.doc, &i.head, &words)
        } else if i.adds() {
            i.anchor(&r.doc).first().map(|a| {
                let text = next_mark(&r.doc, a.block, &words);
                doc::insert(&mut r.doc, a.block, &text)
            })
        } else {
            let at = find(&r.doc, &i.old, &i.place);
            doc::replace(&mut r.doc, &at, &words)
        };
        let Some(done) = done else { return Ok(json!({ "lost": true })) };
        i.undo = Some(done);
        review::keep_doc(x, &r)?;
    }
    i.new = words;
    i.state = "done".into();
    i.judged = x.now;
    if i.whole()
        && let Some(at) = i.at(&r.doc).first()
    {
        i.place = place(&r.doc, at.block);
    }
    put(x, &i)?;
    review::touch(x, r.id)?;
    Ok(json!({ "review": review::view(x, r.id)? }))
}

fn reopen(x: &Cx, id: i64) -> Rpc {
    let (mut i, mut r) = owned(x, id)?;
    if i.state == "done" {
        if let Some(u) = i.undo.take() {
            if !doc::undo(&mut r.doc, &u, &i.place) {
                return Err(user("error.touched"));
            }
            review::keep_doc(x, &r)?;
        }
        i.comment.clear();
        if i.kind == "pick" {
            i.new.clear();
            i.chosen.clear();
        }
    }
    i.state = "open".into();
    i.judged = 0;
    put(x, &i)?;
    review::back_to_judge(x, r.id)?;
    review::touch(x, r.id)?;
    Ok(json!({ "review": review::view(x, r.id)? }))
}

fn limited(a: &Value, key: &str, most: usize) -> Out<String> {
    let t = s(a, key);
    if units(&t) > most { Err(user("error.too_long")) } else { Ok(t) }
}

fn add(x: &Cx, a: &Value) -> Rpc {
    let r = review::get(x, a["review"].as_i64().unwrap_or(0))?;
    let title = limited(a, "title", TITLE)?;
    if title.is_empty() {
        return Err(user("error.name_empty"));
    }
    let risk = Some(s(a, "risk")).filter(|k| RISKS.contains(&k.as_str())).ok_or_else(|| user("error.bad_value"))?;
    let at: Vec<At> = serde_json::from_value(a["at"].clone()).unwrap_or_default();
    let there = at.iter().all(|p| r.doc.b.get(p.block).is_some_and(|b| p.from <= p.to && p.to <= units(&b.text())));
    let old = limited(a, "old", WORDS)?;
    // What was chosen on the screen counts in the spelling of the paper.
    let spot = if there && !old.is_empty() && fold(&words_at(&r.doc, &at)) == fold(&old) { at.clone() } else { find(&r.doc, &old, "") };
    if !old.is_empty() && spot.is_empty() {
        return Err(user("error.gone"));
    }
    let block = spot.first().or(at.first().filter(|_| there)).map(|p| p.block);
    let new = limited(a, "new", WORDS)?;
    let kind = if old.is_empty() { "add" } else { "change" };
    let after = if old.is_empty() { block.map(|b| r.doc.b[b].text()).unwrap_or_default() } else { String::new() };
    let i = Issue {
        review: r.id, risk, title, place: block.map(|b| place(&r.doc, b)).unwrap_or_default(), kind: kind.into(), old: words_at(&r.doc, &spot), new, after, problem: limited(a, "problem", 2_000)?,
        by: x.by.into(), ..Issue::default()
    };
    let id = put(x, &i)?;
    review::back_to_judge(x, r.id)?;
    review::touch(x, r.id)?;
    Ok(json!({ "id": id }))
}

fn word(x: &Cx, a: &Value) -> Rpc {
    let (mut i, r) = owned(x, a["id"].as_i64().unwrap_or(0))?;
    let new = limited(a, "new", WORDS)?;
    if new.is_empty() || i.state == "done" {
        return Err(user("error.bad_value"));
    }
    if i.kind == "pick" {
        match i.choices.iter_mut().find(|c| c.key == "fresh") {
            Some(c) if c.x != new => (c.x, c.about) = (new, String::new()),
            Some(_) => {}
            None => i.choices.push(Choice { key: "fresh".into(), x: new, about: String::new() }),
        }
    } else {
        i.new = new;
    }
    put(x, &i)?;
    review::touch(x, r.id)?;
    Ok(json!({ "issue": i.view(x, &r.doc) }))
}

const REWORD: &str = "You rewrite one clause of a contract the way the person asks.
Rules:
- new: the whole clause after the change, ready to stand in the contract. Keep every part the request does not touch, word for word. Keep the paragraph mark at the start, if there is one.
- Do exactly what `request` asks, nothing more. No explanations, no quotation marks around it.";

fn reword(job: &Job) -> Rpc {
    let a = &job.input;
    let now = s(a, "now");
    let shape = json!({ "type": "object", "properties": { "new": { "type": "string" } }, "required": ["new"], "additionalProperties": false });
    let system = format!("{REWORD}\n- Write in {}, in the style of the clause.\n{DATA}", lang_name(&s(a, "lang")));
    let said = job.model(&system, &json!({ "clause": now, "in_the_contract_now": a["old"], "request": a["say"] }), &shape, WAIT)?;
    let new = same_mark(&now, &s(&said, "new"));
    if new.is_empty() || units(&new) > WORDS {
        return Err(user("error.no_ai"));
    }
    Ok(json!({ "now": now, "new": new, "diff": diff(&now, &new) }))
}

fn start_reword(x: &Cx, a: &Value) -> Rpc {
    let (i, r) = owned(x, a["id"].as_i64().unwrap_or(0))?;
    let say = limited(a, "say", NOTE)?;
    if say.is_empty() {
        return Err(user("error.bad_value"));
    }
    let picked = i.choice(&s(a, "choice")).or(i.choice("theirs")).map(|c| c.x.clone()).filter(|t| !t.is_empty());
    let now = if i.kind == "pick" { picked.or(i.choice("mine").map(|c| c.x.clone())).unwrap_or_default() } else if i.new.is_empty() { i.old.clone() } else { i.new.clone() };
    let input = json!({ "now": now, "old": i.old, "say": say, "lang": doc::lang_of(&r.doc.text()) });
    Ok(json!({ "job": jobs::start(x, "issues.reword", Some(i.id), 1, input, reword)? }))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "issues.add" => add(x, a),
        "issues.confirm" => confirm(x, a),
        "issues.skip" => {
            let (mut i, r) = owned(x, id)?;
            if i.state == "done" {
                return Err(user("error.bad_value"));
            }
            i.state = "skip".into();
            i.judged = x.now;
            put(x, &i)?;
            review::touch(x, r.id)?;
            Ok(json!({ "review": review::view(x, r.id)? }))
        }
        "issues.reopen" => reopen(x, id),
        "issues.note" => {
            let (mut i, r) = owned(x, id)?;
            for (key, kept) in [("reason", &mut i.reason), ("comment", &mut i.comment)] {
                if a[key].is_null() {
                    continue;
                }
                if a["was"].as_str().is_some_and(|was| was != kept.as_str()) {
                    return Ok(json!({ "conflict": { "now": kept } }));
                }
                *kept = limited(a, key, NOTE)?;
            }
            put(x, &i)?;
            review::touch(x, r.id)?;
            Ok(json!({}))
        }
        "issues.word" => word(x, a),
        "issues.reword" => start_reword(x, a),
        _ => Err(user("error.failed")),
    }
}

/// A title no longer than the list can show.
pub fn title(t: &str) -> String {
    short(t.trim(), TITLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_go_with_their_paragraph() {
        assert_eq!(["① 갑은", "2.1 The", "(3) uno", "1. One", "제1조", "2026.1.5 계약", "갑은"].map(mark), ["①", "2.1", "(3)", "1.", "", "", ""]);
        assert_eq!(same_mark("② 옛 글", "새 글"), "② 새 글");
        assert_eq!(same_mark("② 옛 글", "① 새 글"), "② 새 글");
        assert_eq!(same_mark("옛 글", "① 새 글"), "새 글");
        assert_eq!(same_mark("② 옛 글", " "), "");
        assert_eq!(["제2조 2항", "Article 2(1)", "5.2", "5.", "第2条 1項", "¶3"].map(clause), ["제2조", "Article 2", "5.", "5.", "第2条", "¶3"]);
        let d = doc::plain("계약서\n제1조 (가)\n① 하나\n② 둘\n제2조 (나)\n하나뿐");
        assert_eq!([next_mark(&d, 3, "셋"), next_mark(&d, 2, "셋"), next_mark(&d, 5, "둘")], ["③ 셋", "셋", "둘"]);
    }
}
