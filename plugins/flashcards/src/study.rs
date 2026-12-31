//! Answering: which cards come in which order, what an answer does to a card, and the batch that is open.
use crate::app::Now;
use crate::rpc::{Out, user};
use crate::rules::{self, move_box};
use crate::store::{self, Card};
use crate::{ai, day, db, stats};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

const SAID_MAX: usize = 500;

/// The cards of one start: the batch being answered, and those after it. Kept as one setting.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub source: String,
    pub deck: Option<i64>,
    pub direction: String,
    pub method: String,
    size: usize,
    /// Card, and its answer once there is one.
    pub batch: Vec<(i64, Option<i64>)>,
    later: Vec<i64>,
}

impl Session {
    pub fn at(&self) -> usize {
        self.batch.iter().filter(|(_, a)| a.is_some()).count()
    }

    pub fn done(&self) -> bool {
        self.at() == self.batch.len()
    }

    pub fn left(&self) -> usize {
        self.later.len()
    }

    pub fn question(&self) -> Option<i64> {
        self.batch.iter().find(|(_, a)| a.is_none()).map(|(c, _)| *c)
    }

    fn fill(&mut self) {
        let n = self.size.min(self.later.len());
        self.batch = self.later.drain(..n).map(|c| (c, None)).collect();
    }

    pub fn brief(&self) -> Value {
        json!({ "at": (self.at() + 1).min(self.batch.len()), "total": self.batch.len(), "done": self.done(), "answered": self.at() })
    }

    fn save(&self, c: &Connection) -> Out<()> {
        let v = json!({ "id": self.id, "source": self.source, "deck": self.deck, "direction": self.direction, "method": self.method, "size": self.size,
            "batch": self.batch, "later": self.later });
        db::put_setting(c, "session", &v)?;
        Ok(db::bump(c)?)
    }
}

/// The open batch without the cards that are gone.
pub fn session(c: &Connection) -> Out<Option<Session>> {
    let v = db::setting(c, "session")?;
    let Some(id) = v["id"].as_str() else { return Ok(None) };
    let there: HashSet<i64> = db::all(c, "SELECT id FROM cards", [], |r| r.get(0))?.into_iter().collect();
    let batch = v["batch"].as_array().into_iter().flatten().filter_map(|x| Some((x[0].as_i64()?, x[1].as_i64())));
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut s = Session {
        id: id.into(),
        source: text("source"),
        deck: v["deck"].as_i64(),
        direction: text("direction"),
        method: text("method"),
        size: v["size"].as_u64().unwrap_or(10).max(1) as usize,
        batch: batch.filter(|(c, _)| there.contains(c)).collect(),
        later: store::ids(&v["later"]).into_iter().filter(|c| there.contains(c)).collect(),
    };
    if s.batch.is_empty() {
        s.fill();
    }
    Ok((!s.batch.is_empty()).then_some(s))
}

fn need(c: &Connection) -> Out<Session> {
    session(c)?.ok_or_else(|| user("error.no_session"))
}

/// The day a card came back longest ago first, then the lowest box, then the oldest card.
pub fn due(c: &Connection, now: &Now, deck: Option<i64>) -> Out<Vec<i64>> {
    let sql = "SELECT id FROM cards WHERE due <= ?1 AND (?2 IS NULL OR deck_id = ?2) ORDER BY due, box, at, id";
    Ok(db::all(c, sql, params![now.day(), deck], |r| r.get(0))?)
}

fn shuffle(ids: &mut [i64], seed: &str) {
    ids.sort_by_key(|id| {
        let mut h = DefaultHasher::new();
        (seed, id).hash(&mut h);
        h.finish()
    });
}

pub struct Start<'a> {
    pub source: &'a str,
    pub deck: Option<i64>,
    pub direction: &'a str,
    pub method: &'a str,
    pub size: usize,
}

/// Takes the place of an open batch. Answers given there stay.
pub fn start(c: &Connection, now: &Now, want: &Start) -> Out<Session> {
    if let Some(d) = want.deck {
        store::kind_of(c, d)?;
    }
    let id = db::batch();
    let mut cards = match want.source {
        "deck" => store::ids_of(c, want.deck.ok_or_else(|| user("error.no_deck"))?)?,
        "wrong" => {
            let mut wrong = vec![];
            for (card, answer) in need(c)?.batch {
                if let Some(a) = answer
                    && get(c, a)?.verdict.as_deref() == Some("wrong")
                {
                    wrong.push(card);
                }
            }
            wrong
        }
        "often" => stats::often(c, now, want.deck, Some(stats::OFTEN))?.iter().map(|(card, _)| *card).collect(),
        _ => due(c, now, want.deck)?,
    };
    let practice = ["deck", "wrong", "often"].contains(&want.source);
    if cards.is_empty() {
        return Err(user(if practice { "error.nothing_to_practice" } else { "error.nothing_due" }));
    }
    if practice {
        shuffle(&mut cards, &id);
    }
    let mut s = Session {
        id,
        source: if practice { want.source } else { "due" }.into(),
        deck: want.deck,
        direction: if want.direction == "reverse" { "reverse" } else { "forward" }.into(),
        method: if want.method == "flip" { "flip" } else { "write" }.into(),
        size: want.size,
        batch: vec![],
        later: cards,
    };
    s.fill();
    s.save(c)?;
    Ok(s)
}

pub fn next(c: &Connection) -> Out<Session> {
    let mut s = need(c)?;
    if s.done() && s.left() > 0 {
        s.fill();
        s.save(c)?;
    }
    Ok(s)
}

pub fn end(c: &Connection) -> Out<()> {
    db::put_setting(c, "session", &Value::Null)?;
    Ok(db::bump(c)?)
}

/// What the screen starts a round with.
pub fn set_options(c: &Connection, direction: &str, method: &str) -> Out<()> {
    db::put_setting(c, "study", &json!({ "direction": direction, "method": method }))?;
    Ok(db::bump(c)?)
}

#[derive(Debug, Clone)]
pub struct Answer {
    pub id: i64,
    pub card: i64,
    pub day: String,
    pub direction: String,
    pub method: String,
    pub said: String,
    pub verdict: Option<String>,
    pub by: Option<String>,
    ai_verdict: Option<String>,
    why: String,
    hint: String,
    pub review: bool,
    box_before: i64,
}

pub fn get(c: &Connection, id: i64) -> Out<Answer> {
    let of = |r: &Row<'_>| {
        Ok(Answer {
            id: r.get(0)?,
            card: r.get(1)?,
            day: r.get(2)?,
            direction: r.get(3)?,
            method: r.get(4)?,
            said: r.get(5)?,
            verdict: r.get(6)?,
            by: r.get(7)?,
            ai_verdict: r.get(8)?,
            why: r.get(9)?,
            hint: r.get(10)?,
            review: r.get(11)?,
            box_before: r.get(12)?,
        })
    };
    let sql = "SELECT id, card_id, day, direction, method, said, verdict, decided_by, ai_verdict, why, hint, review, box_before FROM answers WHERE id = ?1";
    db::one(c, sql, [id], of)?.ok_or_else(|| user("error.no_card"))
}

impl Answer {
    pub fn json(&self, c: &Connection, grading: bool) -> Rpc {
        let card = store::card(c, self.card)?;
        let deck = store::deck_name(c, card.deck)?;
        let forward = self.direction == "forward";
        let (ask, want) = if forward { (&card.front, &card.back) } else { (&card.back, &card.front) };
        let moved = self.verdict.as_deref().filter(|_| self.review).map(|v| {
            let on = day::read(&self.day).unwrap_or_else(day::today);
            let (to, due) = move_box(self.box_before, on, v == "right");
            json!({ "from": self.box_before, "to": to, "days": rules::DAYS[(to - 1) as usize], "due": day::write(due) })
        });
        let told = self.verdict.is_some() && self.verdict == self.ai_verdict;
        Ok(json!({
            "id": self.id, "card": card.id, "deck": deck.0, "kind": deck.1, "direction": self.direction, "method": self.method, "ask": ask, "want": want,
            "example": card.example, "example_ai": card.example_ai, "back_ai": card.back_ai, "said": self.said, "verdict": self.verdict, "by": self.by,
            "why": if told { &self.why } else { "" }, "hint": if told { &self.hint } else { "" }, "review": self.review, "box": moved,
            "grading": grading && self.verdict.is_none(), "failed": !grading && self.verdict.is_none(), "ask_ai": false,
        }))
    }
}

type Rpc = Out<Value>;

pub enum Said<'a> {
    Words(&'a str),
    Dunno,
    /// Turned over: the person decides.
    Self_(&'a str),
}

/// Keeps the answer to the card that is asked now. True: the letters did not settle it, so the model has to look.
pub fn answer(c: &Connection, now: &Now, card: i64, said: &Said) -> Out<(i64, bool)> {
    let mut s = need(c)?;
    if let Some((_, Some(a))) = s.batch.iter().find(|(id, _)| *id == card) {
        return Ok((*a, false));
    }
    let card: Card = store::card(c, card)?;
    if s.question() != Some(card.id) {
        return Err(user("error.no_session"));
    }
    let (words, verdict, by, method) = match said {
        Said::Self_(v) => ("", Some(if *v == "right" { "right" } else { "wrong" }), "person", "flip"),
        Said::Dunno => ("", Some("wrong"), "match", "write"),
        Said::Words(w) => {
            let kind = store::kind_of(c, card.deck)?;
            let forward = s.direction == "forward";
            let same = if forward { rules::back_matches(&kind, &card.back, w) } else { rules::front_matches(&kind, &card.front, w) };
            let verdict = if same { Some("right") } else { (!forward || rules::is_blank(w)).then_some("wrong") };
            (w.trim(), verdict, "match", "write")
        }
    };
    if words.chars().count() > SAID_MAX {
        return Err(user("bad.said_long"));
    }
    let review = card.due.as_str() <= now.day();
    if review {
        // An answer nobody decided gives its turn to this one.
        c.execute("UPDATE answers SET review = 0 WHERE card_id = ?1 AND review = 1 AND verdict IS NULL", [card.id])?;
    }
    c.execute(
        "INSERT INTO answers (card_id, session, at, day, direction, method, said, review, box_before, due_before) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![card.id, s.id, now.ms, now.day(), s.direction, method, words, review, card.box_, card.due],
    )?;
    let id = c.last_insert_rowid();
    if let Some(v) = verdict {
        decide(c, id, v, by)?;
    }
    if let Some(slot) = s.batch.iter_mut().find(|(c, _)| *c == card.id) {
        slot.1 = Some(id);
    }
    s.save(c)?;
    Ok((id, verdict.is_none()))
}

/// Sets or changes the verdict, and counts the card's box again from what it was before the answer.
pub fn decide(c: &Connection, id: i64, verdict: &str, by: &str) -> Out<()> {
    let a = get(c, id)?;
    if a.verdict.as_deref() == Some(verdict) {
        return Ok(());
    }
    if a.review {
        if db::count(c, "SELECT count(*) FROM answers WHERE card_id = ?1 AND id > ?2 AND review = 1", [a.card, id])? > 0 {
            return Err(user("error.later_review"));
        }
        let (to, due) = move_box(a.box_before, day::read(&a.day).unwrap_or_else(day::today), verdict == "right");
        c.execute("UPDATE cards SET box = ?2, due = ?3 WHERE id = ?1", params![a.card, to, day::write(due)])?;
    }
    let by = if a.ai_verdict.as_deref() == Some(verdict) { "ai" } else { by };
    c.execute("UPDATE answers SET verdict = ?2, decided_by = ?3 WHERE id = ?1", params![id, verdict, by])?;
    Ok(db::bump(c)?)
}

/// What the model said, unless a person was faster.
pub fn graded(c: &Connection, id: i64, g: &ai::Grade) -> Out<()> {
    if get(c, id)?.verdict.is_some() {
        return Ok(());
    }
    c.execute("UPDATE answers SET ai_verdict = ?2, why = ?3, hint = ?4 WHERE id = ?1", params![id, g.verdict, g.why, g.hint])?;
    decide(c, id, &g.verdict, "ai")
}

/// The open batch for the screen. `grading` holds the answers the model is looking at.
pub fn json(c: &Connection, now: &Now, grading: &HashSet<i64>) -> Rpc {
    let Some(s) = session(c)? else { return Ok(Value::Null) };
    let forward = s.direction == "forward";
    let question = match s.question() {
        None => Value::Null,
        Some(id) => {
            let card = store::card(c, id)?;
            let (deck, kind) = store::deck_name(c, card.deck)?;
            let (ask, want) = if forward { (&card.front, &card.back) } else { (&card.back, &card.front) };
            let flip = (s.method == "flip").then(|| json!({ "want": want, "example": card.example, "example_ai": card.example_ai }));
            json!({ "card": id, "deck": deck, "kind": kind, "ask": ask, "flip": flip })
        }
    };
    let mut v = s.brief();
    v["source"] = json!(s.source);
    v["practice"] = json!(s.source != "due");
    v["direction"] = json!(s.direction);
    v["method"] = json!(s.method);
    v["deck"] = json!(s.deck.map(|d| store::deck_name(c, d)).transpose().ok().flatten().map(|d| d.0));
    v["question"] = question;
    v["left"] = json!(s.left());
    v["result"] = result(c, now, &s, grading)?;
    Ok(v)
}

fn result(c: &Connection, now: &Now, s: &Session, grading: &HashSet<i64>) -> Rpc {
    let mut answers = vec![];
    for id in s.batch.iter().filter_map(|(_, a)| *a) {
        answers.push(get(c, id)?.json(c, grading.contains(&id))?);
    }
    let count = |f: &dyn Fn(&Value) -> bool| answers.iter().filter(|a| f(a)).count() as i64;
    let right = count(&|a| a["verdict"] == "right");
    let decided = count(&|a| !a["verdict"].is_null());
    let busy = count(&|a| a["grading"] == true);
    let total = answers.len() as i64;
    answers.sort_by_key(|a| match a["verdict"].as_str() {
        Some("wrong") => 0,
        None => 1,
        _ => 2,
    });
    let tomorrow = db::count(c, "SELECT count(*) FROM cards WHERE due = ?1", [day::write(day::plus(now.date, 1))])?;
    Ok(json!({ "total": total, "decided": decided, "right": right, "percent": rules::percent(right, decided), "grading": busy, "open": total - decided - busy, "tomorrow": tomorrow, "answers": answers }))
}
