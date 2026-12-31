//! What the screen and the tools show of the rows: time left, the board, what to look after, pass rates, and material for an answer.
use crate::draft::{self, Old};
use crate::rpc::Out;
use crate::store::{Card, Done, Event, Experience, Question, Store, draft_text};
use crate::text::Texts;
use crate::{day, db, matching};
use chrono::{Datelike, Duration, NaiveDateTime, NaiveTime};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

pub const COLUMNS: [&str; 7] = ["writing", "submitted", "doc_pass", "first_pass", "second_pass", "final_pass", "stopped"];
const RATES: [&str; 4] = ["doc", "first", "second", "final"];
const HOT_DAYS: i64 = 3;
const AHEAD_DAYS: i64 = 7;

/// The end of the day when no time is given.
fn moment(date: &str, time: Option<&str>) -> Option<NaiveDateTime> {
    let end = NaiveTime::from_hms_opt(23, 59, 0)?;
    Some(day::read(date)?.and_time(time.and_then(day::read_time).unwrap_or(end)))
}

pub fn due(date: &str, time: Option<&str>, now: NaiveDateTime) -> Value {
    let Some(on) = day::read(date) else { return undated("unknown") };
    let days = (on - now.date()).num_days();
    let (kind, n) = match time.and_then(day::read_time).map(|t| on.and_time(t) - now) {
        Some(left) if left <= Duration::zero() => ("past", 0),
        Some(left) if left >= Duration::days(1) => ("days", days),
        Some(left) if left >= Duration::hours(1) => ("hours", left.num_hours()),
        Some(left) => ("minutes", left.num_minutes().max(1)),
        None if days > 0 => ("days", days),
        None if days == 0 => ("today", 0),
        None => ("past", 0),
    };
    json!({ "kind": kind, "n": n, "hot": days <= HOT_DAYS, "date": date, "time": time })
}

fn undated(kind: &str) -> Value {
    json!({ "kind": kind, "n": 0, "hot": false, "date": null, "time": null })
}

fn deadline_due(card: &Card, now: NaiveDateTime) -> Value {
    match &card.deadline_date {
        Some(date) if card.deadline_kind == "date" => due(date, card.deadline_time.as_deref(), now),
        _ => undated(&card.deadline_kind),
    }
}

pub fn event_json(e: &Event, now: NaiveDateTime) -> Value {
    let due = due(&e.date, e.time.as_deref(), now);
    json!({ "id": e.id, "rev": e.rev, "card_id": e.card_id, "title": e.title, "kind": e.kind, "date": e.date, "time": e.time, "note": e.note, "past": due["kind"] == "past", "due": due })
}

pub fn column(card: &Card) -> &str {
    if card.stopped() { "stopped" } else { &card.stage }
}

/// Year and half a card was made in: February to July, August to January of the next year.
pub fn season(card: &Card) -> (i32, u32) {
    let on = day::read(card.created_at.get(..10).unwrap_or_default()).unwrap_or_default();
    match on.month() {
        1 => (on.year() - 1, 2),
        2..=7 => (on.year(), 1),
        _ => (on.year(), 2),
    }
}

fn season_key(card: &Card) -> String {
    let (year, half) = season(card);
    format!("{year}-{half}")
}

/// How many of the four rounds the card passed, and whether it failed the next one.
fn passed(stage: &str) -> (usize, bool) {
    match stage {
        "doc_fail" => (0, true),
        "doc_pass" => (1, false),
        "first_fail" => (1, true),
        "first_pass" => (2, false),
        "second_fail" => (2, true),
        "second_pass" => (3, false),
        "final_fail" => (3, true),
        "final_pass" => (4, false),
        _ => (0, false),
    }
}

fn rates(cards: &[&Card]) -> Vec<Value> {
    let rate = |(n, key): (usize, &&str)| {
        let pass = cards.iter().filter(|c| passed(&c.stage).0 > n).count();
        let of = pass + cards.iter().filter(|c| passed(&c.stage) == (n, true)).count();
        json!({ "key": key, "pass": pass, "of": of, "percent": (of > 0).then(|| (pass * 200 + of) / (of * 2)) })
    };
    RATES.iter().enumerate().map(rate).collect()
}

fn low(s: &str) -> String {
    s.to_lowercase()
}

/// Whether every word of `q` is in the text, in any case.
pub fn holds(text: &str, q: &str) -> bool {
    let text = low(text);
    low(q).split_whitespace().all(|w| text.contains(w))
}

/// Every card out of the trash with its questions and dates, read at once.
pub struct Book {
    now: NaiveDateTime,
    pub cards: Vec<Card>,
    questions: HashMap<i64, Vec<Question>>,
    events: HashMap<i64, Vec<Event>>,
}

impl Book {
    pub fn read(s: &Store) -> Out<Self> {
        Ok(Self::of(s.now, s.cards()?, s.questions(None)?, s.events(None)?))
    }

    fn of(now: NaiveDateTime, cards: Vec<Card>, questions: Vec<Question>, events: Vec<Event>) -> Self {
        let mut book = Book { now, cards, questions: HashMap::new(), events: HashMap::new() };
        for q in questions {
            book.questions.entry(q.card_id).or_default().push(q);
        }
        for e in events {
            book.events.entry(e.card_id).or_default().push(e);
        }
        book
    }

    fn questions(&self, card: &Card) -> &[Question] {
        self.questions.get(&card.id).map_or(&[], Vec::as_slice)
    }

    fn next(&self, card: &Card) -> Option<(NaiveDateTime, &Event)> {
        if card.stopped() {
            return None;
        }
        let ahead = |e: &&Event| due(&e.date, e.time.as_deref(), self.now)["kind"] != "past";
        self.events.get(&card.id)?.iter().filter(ahead).filter_map(|e| Some((moment(&e.date, e.time.as_deref())?, e))).min_by_key(|(at, e)| (*at, e.id))
    }

    fn deadline(&self, card: &Card) -> Option<NaiveDateTime> {
        moment(card.deadline_date.as_deref()?, card.deadline_time.as_deref())
    }

    fn late(&self, card: &Card) -> bool {
        deadline_due(card, self.now)["kind"] == "past"
    }

    pub fn card(&self, card: &Card) -> Value {
        let questions = self.questions(card);
        let done = questions.iter().filter(|q| q.status() == "done").count();
        json!({
            "id": card.id, "rev": card.rev, "company": card.company, "role": card.role, "employment": card.employment,
            "stage": card.stage, "column": column(card), "stage_at": card.stage_at,
            "deadline_kind": card.deadline_kind, "deadline_date": card.deadline_date, "deadline_time": card.deadline_time,
            "due": if card.stage == "writing" { deadline_due(card, self.now) } else { Value::Null },
            "progress": if questions.is_empty() { Value::Null } else { json!({ "done": done, "total": questions.len() }) },
            "left": questions.len() - done, "next": self.next(card).map(|(_, e)| event_json(e, self.now)), "sample": card.sample, "season": season_key(card),
        })
    }

    /// Cards of a season (`2026-2`, empty for all) with every word of `q` in the company or role.
    pub fn filter(&self, season: &str, q: &str) -> Vec<&Card> {
        self.cards.iter().filter(|c| (season.is_empty() || season_key(c) == season) && holds(&c.name(), q)).collect()
    }

    fn column<'a>(&self, key: &str, cards: &[&'a Card]) -> Vec<&'a Card> {
        let mut own: Vec<&Card> = cards.iter().copied().filter(|c| column(c) == key).collect();
        own.sort_by_key(|c| (Reverse(c.stage_at.clone()), Reverse(c.id)));
        if key == "writing" {
            own.sort_by_key(|c| match self.deadline(c) {
                Some(at) if self.late(c) => (1, (self.now - at).num_seconds()),
                Some(at) => (0, (at - self.now).num_seconds()),
                None => (2, 0),
            });
        } else {
            own.sort_by_key(|c| self.next(c).map_or((true, NaiveDateTime::MAX), |(at, _)| (false, at)));
        }
        own
    }

    fn sorted(&self, cards: &[&Card]) -> Vec<Value> {
        COLUMNS.iter().map(|key| json!({ "key": key, "cards": self.column(key, cards).into_iter().map(|c| self.card(c)).collect::<Vec<_>>() })).collect()
    }

    /// Deadlines and dates of the next days, the nearest first, then what is past its deadline and not handed in.
    pub fn todo(&self) -> Vec<Value> {
        let last = self.now.date() + Duration::days(AHEAD_DAYS);
        let mut found: Vec<((bool, i64, i64), Value)> = vec![];
        for c in &self.cards {
            let questions = self.questions(c);
            let open = questions.iter().find(|q| q.status() != "done").or(questions.first());
            let left = questions.iter().filter(|q| q.status() != "done").count();
            let row = |kind: &str, due: Value, event: Option<&Event>| {
                json!({ "type": kind, "card_id": c.id, "company": c.company, "due": due, "left": left, "total": questions.len(),
                    "title": event.map(|e| &e.title), "kind": event.map(|e| &e.kind), "event_id": event.map(|e| e.id), "question_id": open.map(|q| q.id) })
            };
            if let Some(at) = self.deadline(c).filter(|_| c.stage == "writing") {
                let (late, away) = (self.late(c), (at - self.now).num_seconds());
                if late || at.date() <= last {
                    found.push(((late, away.abs(), c.id), row(if late { "late" } else { "deadline" }, deadline_due(c, self.now), None)));
                }
            }
            if let Some((at, e)) = self.next(c).filter(|(at, _)| c.stage != "final_pass" && at.date() <= last) {
                found.push(((false, (at - self.now).num_seconds(), c.id), row("event", due(&e.date, e.time.as_deref(), self.now), Some(e))));
            }
        }
        found.sort_by_key(|(place, _)| *place);
        found.into_iter().map(|(_, row)| row).collect()
    }

    pub fn seasons(&self) -> Vec<Value> {
        let mut n: BTreeMap<(i32, u32), usize> = BTreeMap::new();
        for c in &self.cards {
            *n.entry(season(c)).or_default() += 1;
        }
        n.iter().rev().map(|((year, half), n)| json!({ "key": format!("{year}-{half}"), "year": year, "half": half, "n": n })).collect()
    }

    pub fn view(&self, season: &str, q: &str) -> Value {
        let shown = self.filter(season, q);
        json!({
            "total": self.cards.len(), "mine": self.cards.iter().filter(|c| !c.sample).count(), "shown": shown.len(),
            "going": self.cards.iter().filter(|c| !c.over()).count(),
            "columns": self.sorted(&shown), "rates": rates(&shown), "todo": self.todo(), "seasons": self.seasons(),
        })
    }
}

fn versions(s: &Store, card: Option<i64>) -> Out<HashMap<i64, i64>> {
    let of = if card.is_some() { "question_id IN (SELECT id FROM questions WHERE card_id = ?1)" } else { "?1 IS NULL" };
    let sql = format!("SELECT question_id, count(*) FROM history WHERE {of} GROUP BY question_id");
    Ok(db::all(s.c, &sql, [card], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

fn question_json(n: usize, q: &Question, company: &str, companies: &[String], kept: &HashMap<i64, i64>) -> Value {
    json!({ "id": q.id, "rev": q.rev, "card_id": q.card_id, "n": n + 1, "text": q.text, "limit": q.most, "unit": q.unit, "spaces": q.spaces, "answer": q.answer,
        "count": q.count(&q.answer), "status": q.status(), "over": q.over(&q.answer), "blanks": crate::count::blanks(&q.answer),
        "others": matching::others(&q.answer, company, companies), "history": kept.get(&q.id).unwrap_or(&0) })
}

/// Questions of the cards out of the trash that `of` takes, with the names of the company and the role.
pub fn questions(s: &Store, of: impl Fn(&Card) -> bool) -> Out<Vec<Value>> {
    let (book, kept) = (Book::read(s)?, versions(s, None)?);
    let mut all = vec![];
    for card in book.cards.iter().filter(|c| of(c)) {
        let companies: Vec<String> = book.cards.iter().filter(|c| c.id != card.id).map(|c| c.company.clone()).collect();
        for (n, q) in book.questions(card).iter().enumerate() {
            let mut v = question_json(n, q, &card.company, &companies, &kept);
            v["company"] = json!(card.company);
            v["role"] = json!(card.role);
            all.push(v);
        }
    }
    Ok(all)
}

pub fn has(e: &Experience, q: &str) -> bool {
    holds(&format!("{}\n{}\n{}\n{}", e.title, e.period, e.body, e.tags.join(" ")), q)
}

/// One card with everything of it, in the trash or not.
pub fn full(s: &Store, id: i64) -> Done<Value> {
    let card = s.card(id)?;
    let companies: Vec<String> = s.cards()?.into_iter().filter(|c| c.id != id).map(|c| c.company).collect();
    let kept = versions(s, Some(id))?;
    let mut events: Vec<(bool, i64, Value)> = s
        .events(Some(id))?
        .iter()
        .map(|e| {
            let v = event_json(e, s.now);
            let away = moment(&e.date, e.time.as_deref()).map_or(0, |at| (at - s.now).num_seconds().abs());
            (v["past"] == true, away, v)
        })
        .collect();
    events.sort_by_key(|(past, away, v)| (*past, *away, v["id"].as_i64()));
    let source = s.source(&card)?;
    let book = Book::of(s.now, vec![card.clone()], s.questions(Some(id))?, s.events(Some(id))?);
    let mut v = book.card(&card);
    v["memo"] = json!(card.memo);
    v["wants"] = json!(card.wants);
    v["source"] = json!(source);
    v["created_on"] = json!(card.created_at.get(..10));
    v["trashed"] = json!(card.trashed_at.is_some());
    v["questions"] = book.questions(&card).iter().enumerate().map(|(n, q)| question_json(n, q, &card.company, &companies, &kept)).collect();
    v["events"] = events.into_iter().map(|(_, _, v)| v).collect();
    Ok(v)
}

fn part(s: &Store, card: i64, k: &str, id: i64) -> Done<Value> {
    Ok(full(s, card)?[k].as_array().into_iter().flatten().find(|v| v["id"] == id).cloned().unwrap_or(Value::Null))
}

pub fn question(s: &Store, id: i64) -> Done<Value> {
    part(s, s.question(id)?.1.id, "questions", id)
}

pub fn event(s: &Store, id: i64) -> Done<Value> {
    part(s, s.event(id)?.1.id, "events", id)
}

/// The card as a text to paste somewhere: every question with its answer and length.
pub fn copy(s: &Store, id: i64, texts: &Texts, lang: &str) -> Done<String> {
    let card = s.card(id)?;
    let mut out = if card.role.is_empty() { card.company.clone() } else { format!("{} - {}", card.company, card.role) };
    for (n, q) in s.questions(Some(id))?.iter().enumerate() {
        let answer = if q.answer.trim().is_empty() { texts.t(lang, "copy.empty", &[]) } else { q.answer.trim_end().to_string() };
        let key = format!("copy.{}{}", if q.most.is_some() { "of_" } else { "" }, q.unit);
        let count = texts.t(lang, &key, &[("n", q.count(&q.answer).to_string()), ("max", q.most.unwrap_or(0).to_string())]);
        out += &format!("\n\n{}. {}\n{answer}\n{count}", n + 1, q.text);
    }
    Ok(out)
}

pub fn trash(s: &Store) -> Out<Vec<Value>> {
    let row = |c: &Card| {
        json!({ "id": c.id, "company": c.company, "role": c.role, "stage": c.stage, "trashed_on": c.trashed_at.as_deref().and_then(|at| at.get(..10)), "days_left": s.days_left(c) })
    };
    Ok(s.trashed()?.iter().map(row).collect())
}

/// Answers on other cards than `except`, the latest first, with the id of their card.
pub fn olds(s: &Store, except: Option<i64>) -> Out<Vec<(i64, Old)>> {
    let row = |r: &rusqlite::Row| Ok((r.get(0)?, Old { id: r.get(1)?, company: r.get(2)?, question: r.get(3)?, answer: r.get(4)? }));
    let all = db::all(
        s.c,
        "SELECT c.id, q.id, c.company, q.text, q.answer FROM questions q JOIN cards c ON c.id = q.card_id
         WHERE c.trashed_at IS NULL AND c.id IS NOT ?1 AND q.answer <> '' ORDER BY q.updated_at DESC, q.id DESC",
        [except],
        row,
    )?;
    Ok(all.into_iter().filter(|(_, o): &(i64, Old)| !o.answer.trim().is_empty()).collect())
}

/// How near experiences and old answers are to a question of a card.
struct Near {
    queries: Vec<String>,
}

impl Near {
    fn to(q: &Question, card: &Card) -> Self {
        Near { queries: std::iter::once(q.text.clone()).chain(card.wants.iter().cloned()).collect() }
    }

    fn score(&self, title: &str, tags: &[String], body: &str) -> i64 {
        matching::score(&self.queries.iter().map(String::as_str).collect::<Vec<_>>(), title, tags, body)
    }

    fn experience(&self, e: &Experience) -> i64 {
        self.score(&e.title, &e.tags, &e.body)
    }

    fn old(&self, o: &Old) -> i64 {
        self.score(&o.question, &[], "")
    }
}

/// Experiences, then answers of other cards, that hold every word of `q`: the nearest to the question first, or the latest.
/// They are not mixed by score, as questions share so many words that old answers would always come first.
pub fn materials(s: &Store, question: Option<i64>, q: &str, most: usize) -> Done<Vec<Value>> {
    let about = question.map(|id| s.question(id)).transpose()?;
    let near = about.as_ref().map(|(q, card)| Near::to(q, card));
    let mut experiences: Vec<Experience> = s.experiences()?.into_iter().filter(|e| has(e, q)).collect();
    let mut olds = olds(s, about.as_ref().map(|(_, card)| card.id))?;
    olds.retain(|(_, o)| holds(&format!("{}\n{}\n{}", o.company, o.question, o.answer), q));
    if let Some(near) = near {
        experiences.sort_by_key(|e| Reverse(near.experience(e)));
        olds.sort_by_key(|(_, o)| Reverse(near.old(o)));
    }
    experiences.truncate(most - olds.len().min(most / 3));
    olds.truncate(most - experiences.len());
    let experience = |e: &Experience| json!({ "type": "experience", "id": e.id, "rev": e.rev, "title": e.title, "period": e.period, "tags": e.tags, "body": e.body });
    let old = |(card, o): &(i64, Old)| json!({ "type": "answer", "id": o.id, "card_id": card, "company": o.company, "question": o.question, "text": o.answer });
    Ok(experiences.iter().map(experience).chain(olds.iter().map(old)).collect())
}

pub fn for_draft(e: &Experience) -> draft::Experience {
    draft::Experience { id: e.id, title: e.title.clone(), period: e.period.clone(), tags: e.tags.clone(), body: e.body.clone() }
}

/// The kept draft of a question, counted by the limit the question has now.
pub fn draft(s: &Store, q: &Question) -> Out<Value> {
    let Some(mut v) = s.draft(q.id)? else { return Ok(Value::Null) };
    let text = draft_text(&v);
    let changed = v["question"] != q.text || v["limit"] != q.limit();
    if let Some(o) = v.as_object_mut() {
        o.remove("question");
        o.remove("limit");
    }
    v["count"] = json!(q.count(&text));
    v["over"] = json!(q.over(&text));
    v["changed"] = json!(changed);
    v["text"] = json!(text);
    Ok(v)
}

/// The draft with everything it could be written from. `on` marks what is taken when the person does not choose.
pub fn draft_desk(s: &Store, id: i64) -> Done<Value> {
    let (q, card) = s.question(id)?;
    let near = Near::to(&q, &card);
    let (mut experiences, mut olds) = (s.experiences()?, olds(s, Some(card.id))?);
    let given: Vec<draft::Experience> = experiences.iter().map(for_draft).collect();
    let (on, on_olds) = draft::choose(&q.text, &card.wants, &given, &olds.iter().map(|(_, o)| o.clone()).collect::<Vec<_>>());
    experiences.sort_by_key(|e| (!on.contains(&e.id), Reverse(near.experience(e))));
    olds.sort_by_key(|(_, o)| (!on_olds.contains(&o.id), Reverse(near.old(o))));
    let experience = |e: &Experience| json!({ "id": e.id, "title": e.title, "period": e.period, "body": e.body, "on": on.contains(&e.id) });
    let old = |(_, o): &(i64, Old)| json!({ "id": o.id, "company": o.company, "question": o.question, "text": o.answer, "on": on_olds.contains(&o.id) });
    Ok(json!({ "draft": draft(s, &q)?, "experiences": experiences.iter().map(experience).collect::<Vec<_>>(), "answers": olds.iter().map(old).collect::<Vec<_>>() }))
}
