//! What the tools change, and what those that need approval would do. The checks of `store` hold for each of them.
use crate::app::App;
use crate::board::{self, Book};
use crate::shape::tell;
use crate::store::{self, Card, Done, Stop, Store, TRASH_DAYS, list};
use crate::text::Texts;
use crate::tools::{EDIT, EDIT_EVENT, EDIT_EXPERIENCE, EDIT_QUESTION, EVENTS, EXPERIENCES, FIND, QUESTIONS, explain};
use crate::{exchange, sample};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const NAMED: usize = 5;
const ANSWER_LINES: usize = 2;

/// Names the thing that stopped a change. Nothing is changed when any of them does.
pub fn at<T>(place: impl std::fmt::Display, done: Done<T>) -> Done<T> {
    done.map_err(|stop| {
        let told = match stop {
            Stop::Fault(f) => explain(f).1,
            Stop::Reply(v) if v["gone"] == "trash" => format!("The application is in the trash. Bring it back with `restore` of {EDIT} first"),
            Stop::Reply(_) => format!("There is no such item. Take ids from {FIND}, {QUESTIONS}, {EVENTS} or {EXPERIENCES}"),
        };
        tell(format!("{place}: {told}. Nothing was changed.")).into()
    })
}

pub fn done(told: impl Into<String>, result: Value) -> Done<Value> {
    Ok(json!({ "summary": told.into(), "result": result }))
}

/// The answer to a change that names an older `rev`: what the values are now.
fn stale(now: Vec<Value>) -> Stop {
    Stop::Reply(json!({ "summary": "Nothing was changed: it was changed since you read it. `now` holds the latest values with their `rev`. Look at them and call again.",
        "result": { "changed": false, "now": now } }))
}

fn whole(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}

fn set(v: &Value, but: &[&str]) -> Value {
    let fields: Map<String, Value> = v.as_object().into_iter().flatten().filter(|(k, _)| !["id", "rev"].contains(&k.as_str()) && !but.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    json!({ "set": fields, "force": true })
}

/// Changes rows of one kind, all or none, and gives their values before. `now` reads a row with its `rev`.
fn update(given: &[Value], what: &str, now: impl Fn(i64) -> Done<Value>, change: impl Fn(i64, &Value, &Value) -> Done<()>) -> Done<Vec<Value>> {
    let place = |n: usize| format!("{what} {}", n + 1);
    let before = given.iter().enumerate().map(|(n, v)| at(place(n), now(whole(v, "id")))).collect::<Done<Vec<_>>>()?;
    let old: Vec<Value> = given.iter().zip(&before).filter(|(v, was)| v["rev"] != was["rev"]).map(|(_, was)| was.clone()).collect();
    if !old.is_empty() {
        return Err(stale(old));
    }
    for (n, (v, was)) in given.iter().zip(&before).enumerate() {
        at(place(n), change(whole(v, "id"), v, was))?;
    }
    Ok(before)
}

fn ids_of(given: &[Value]) -> Vec<i64> {
    store::ids(&given.iter().map(|v| v["id"].clone()).collect())
}

fn add_cards(s: &Store, args: &Value) -> Done<Value> {
    let given = list(args, "cards");
    let there = if args["allow_duplicate"] == true { vec![] } else { s.already(given)? };
    if !there.is_empty() {
        return Err(Stop::Reply(json!({
            "summary": "Nothing was added: the same company and role is there already. Add it with `allow_duplicate` only when the user says so.",
            "result": { "ids": [], "already_there": there }
        })));
    }
    let source = at("`source`", s.add_source(args["source"].as_str().unwrap_or_default()))?;
    let ids = given.iter().enumerate().map(|(n, c)| at(format!("Application {}", n + 1), s.add_card(c, source))).collect::<Done<Vec<_>>>()?;
    done(format!("{} applications added.", ids.len()), json!({ "ids": ids, "already_there": [] }))
}

fn update_cards(s: &Store, args: &Value) -> Done<Value> {
    let now = |id: i64| {
        let was = s.open_card(id)?;
        let mut values = was.values();
        for (k, v) in [("id", json!(was.id)), ("rev", json!(was.rev)), ("stage", json!(was.stage))] {
            values[k] = v;
        }
        Ok(values)
    };
    let given = list(args, "cards");
    let before = update(given, "Application", now, |id, c, _| {
        s.update_card(id, &set(c, &["stage"]))?;
        c["stage"].as_str().map_or(Ok(()), |stage| s.set_stage(id, None, stage).map(|_| ()))
    })?;
    let (ids, book) = (ids_of(given), Book::read(s)?);
    let cards: Vec<Value> = book.cards.iter().filter(|c| ids.contains(&c.id)).map(|c| book.card(c)).collect();
    done(format!("{} applications changed.", ids.len()), json!({ "changed": true, "before": before, "cards": cards }))
}

fn add_questions(s: &Store, args: &Value) -> Done<Value> {
    let card = whole(args, "card_id");
    at("`card_id`", s.open_card(card))?;
    let ids = at("The questions", s.add_questions(card, list(args, "questions")))?;
    done(format!("{} questions added.", ids.len()), json!({ "ids": ids, "questions": board::full(s, card)?["questions"] }))
}

fn update_questions(s: &Store, args: &Value) -> Done<Value> {
    const LIMIT: [&str; 3] = ["limit", "unit", "spaces"];
    let given = list(args, "questions");
    let before = update(given, "Question", |id| board::question(s, id), |id, q, was| {
        let mut change = set(q, &LIMIT);
        if LIMIT.iter().any(|k| q.get(*k).is_some()) {
            change["set"]["limit"] = LIMIT.iter().map(|k| (k.to_string(), q.get(*k).unwrap_or(&was[*k]).clone())).collect();
        }
        s.update_question(id, &change)
    })?;
    let now = ids_of(given).into_iter().map(|id| board::question(s, id)).collect::<Done<Vec<_>>>()?;
    done(format!("{} questions changed.", now.len()), json!({ "changed": true, "before": before, "questions": now }))
}

fn order_questions(s: &Store, args: &Value) -> Done<Value> {
    let (card, order) = (whole(args, "card_id"), store::ids(&args["order"]));
    at("`card_id`", s.open_card(card))?;
    let there: Vec<i64> = s.questions(Some(card))?.iter().map(|q| q.id).collect();
    if order.len() != there.len() || there.iter().any(|id| !order.contains(id)) {
        return Err(tell(format!("`order` must hold every question of the application once: {there:?}. Nothing was changed.")).into());
    }
    s.order_questions(card, &order)?;
    done("Questions put in order.", json!({ "changed": true, "questions": board::full(s, card)?["questions"] }))
}

/// The question an answer is written to, unless it was changed since it was read.
fn asked(s: &Store, args: &Value) -> Done<i64> {
    let id = whole(args, "question_id");
    let (was, _) = at("`question_id`", s.question(id))?;
    match args["rev"].as_i64() {
        Some(rev) if rev != was.rev => Err(stale(vec![board::question(s, id)?])),
        None if args["how"] != "append" && !was.answer.trim().is_empty() => Err(tell("Replacing an answer needs `rev`, the number you read with it. Nothing was changed.").into()),
        _ => Ok(id),
    }
}

fn wrote(s: &Store, id: i64) -> Done<Value> {
    let mut q = board::question(s, id)?;
    let told = match q["over"].as_i64() {
        Some(over) if over > 0 => format!("Answer written: {} of {}, {over} over the limit. Shorten it and write it again.", q["count"], q["limit"]),
        _ => format!("Answer written: {} long, limit {}.", q["count"], q["limit"]),
    };
    if let Some(o) = q.as_object_mut() {
        o.remove("answer");
    }
    q["changed"] = json!(true);
    done(told, q)
}

fn update_events(s: &Store, args: &Value) -> Done<Value> {
    let given = list(args, "events");
    let before = update(given, "Date", |id| board::event(s, id), |id, e, _| s.update_event(id, &set(e, &[])))?;
    let now = ids_of(given).into_iter().map(|id| board::event(s, id)).collect::<Done<Vec<_>>>()?;
    done(format!("{} dates changed.", now.len()), json!({ "changed": true, "before": before, "events": now }))
}

fn revs(s: &Store, ids: &[i64]) -> Done<Value> {
    ids.iter().map(|id| Ok(json!({ "id": id, "rev": s.experience(*id)?.rev }))).collect()
}

fn cards(s: &Store, ids: &[i64], trashed: bool) -> Done<Vec<Card>> {
    let mut found = vec![];
    for id in ids {
        let card = at(format!("Application {id}"), s.card(*id))?;
        if card.trashed_at.is_some() != trashed {
            return Err(tell(format!("Application {id} is {} the trash. Nothing was changed.", if trashed { "not in" } else { "already in" })).into());
        }
        found.push(card);
    }
    Ok(found)
}

pub fn run(app: &App, s: &Store, tool: &str, action: &str, args: &Value) -> Done<Value> {
    let ids = store::ids(&args["ids"]);
    match (tool, action) {
        (EDIT, "add") => add_cards(s, args),
        (EDIT, "update") => update_cards(s, args),
        (EDIT, "trash") => {
            cards(s, &ids, false)?;
            done(format!("{} applications moved to the trash. `restore` brings them back for {TRASH_DAYS} days.", s.trash(&ids)?), json!({ "ids": ids }))
        }
        (EDIT, _) => {
            cards(s, &ids, true)?;
            done(format!("{} applications restored.", s.restore(&ids)?), json!({ "ids": ids }))
        }
        (EDIT_QUESTION, "add") => add_questions(s, args),
        (EDIT_QUESTION, "update") => update_questions(s, args),
        (EDIT_QUESTION, "order") => order_questions(s, args),
        (EDIT_QUESTION, "write_answer") => {
            let id = asked(s, args)?;
            at("`text`", s.put_answer(id, &args["text"], args["how"] == "append"))?;
            wrote(s, id)
        }
        (EDIT_QUESTION, "restore_answer") => {
            let id = asked(s, args)?;
            at("`history_id`", s.restore_answer(id, whole(args, "history_id")))?;
            wrote(s, id)
        }
        (EDIT_QUESTION, _) => {
            let id = asked(s, args)?;
            if s.draft(id)?.is_none() {
                return Err(tell("No draft waits beside this answer. Nothing was changed.").into());
            }
            at("The draft", s.use_draft(id, args["how"] == "append"))?;
            wrote(s, id)
        }
        (EDIT_EVENT, "add") => {
            let card = whole(args, "card_id");
            at("`card_id`", s.open_card(card))?;
            let ids = list(args, "events").iter().enumerate().map(|(n, e)| at(format!("Date {}", n + 1), s.add_event(card, e))).collect::<Done<Vec<_>>>()?;
            done(format!("{} dates added.", ids.len()), json!({ "ids": ids, "events": board::full(s, card)?["events"] }))
        }
        (EDIT_EVENT, _) => update_events(s, args),
        (EDIT_EXPERIENCE, "add") => {
            let mut ids = vec![];
            // The first one given becomes the latest, as on the screen.
            for (n, e) in list(args, "experiences").iter().enumerate().rev() {
                ids.insert(0, at(format!("Experience {}", n + 1), s.add_experiences(std::slice::from_ref(e)))?[0]);
            }
            done(format!("{} experiences added.", ids.len()), json!({ "experiences": revs(s, &ids)? }))
        }
        (EDIT_EXPERIENCE, "update") => {
            let given = list(args, "experiences");
            let before = update(given, "Experience", |id| Ok(s.experience(id)?.json()), |id, e, _| s.update_experience(id, &set(e, &[])))?;
            let ids = ids_of(given);
            done(format!("{} experiences changed.", ids.len()), json!({ "changed": true, "experiences": revs(s, &ids)?, "before": before }))
        }
        (EDIT_EXPERIENCE, _) => {
            let ids = exchange::take(s, &app.now_word(), list(args, "careers"))?;
            done(format!("{} experiences added.", ids.len()), json!({ "ids": ids }))
        }
        _ => {
            let e = app.env();
            let added = sample::load(s, &e.texts, &e.lang, args["only"] == "experiences")?;
            done(if added > 0 { "Samples added. They are made up." } else { "The sample is there already. Nothing was added." }, json!({ "added": added }))
        }
    }
}

type Work = Box<dyn FnOnce(&Store) -> Done<Value>>;

pub struct Plan {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Texts of a card in the language of the person who reads it.
pub struct Say<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn more(&self, n: usize) -> String {
        self.texts.t(self.lang, "card.more", &[("n", n.to_string())])
    }

    fn some(&self, all: &[String]) -> String {
        let mut lines: Vec<String> = all.iter().take(NAMED).cloned().collect();
        if all.len() > NAMED {
            lines.push(self.more(all.len() - NAMED));
        }
        lines.join("\n")
    }
}

fn beginning(answer: &str) -> String {
    let lines: Vec<&str> = answer.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut text = lines.iter().take(ANSWER_LINES).copied().collect::<Vec<_>>().join("\n");
    if lines.len() > ANSWER_LINES {
        text += " …";
    }
    text
}

/// `title` is the text key of the card, which names what is removed.
pub fn plan(s: &Store, title: &str, args: &Value, say: &Say) -> Done<Plan> {
    let ids = store::ids(&args["ids"]);
    let count = (say.t("card.count"), ids.len().to_string());
    let (rows, stamp, work): (_, _, Work) = match title {
        "card.delete_questions" => {
            let found = ids.iter().map(|id| at(format!("Question {id}"), s.question(*id))).collect::<Done<Vec<_>>>()?;
            let mut rows = vec![count];
            for (q, card) in found.iter().take(NAMED) {
                let answer = if q.answer.trim().is_empty() { say.t("copy.empty") } else { beginning(&q.answer) };
                rows.extend([(say.t("card.company"), card.name()), (say.t("card.question"), q.text.clone()), (say.t("card.answer"), answer)]);
            }
            if found.len() > NAMED {
                rows.push((say.t("card.question"), say.more(found.len() - NAMED)));
            }
            let mark = stamp(&found.iter().map(|(q, card)| (q.id, &q.text, &q.answer, card.name())).collect::<Vec<_>>());
            (rows, mark, Box::new(move |s| {
                ids.iter().try_for_each(|id| s.delete_question(*id))?;
                done(format!("{} questions removed.", ids.len()), json!({ "ids": ids }))
            }))
        }
        "card.drop_draft" => {
            let id = whole(args, "question_id");
            let (q, card) = at("`question_id`", s.question(id))?;
            let draft = s.draft(id)?.ok_or_else(|| tell("No draft waits beside this answer. Nothing was changed."))?;
            let rows = vec![(say.t("card.company"), card.name()), (say.t("card.question"), q.text.clone()), (say.t("draft.tab"), beginning(&store::draft_text(&draft)))];
            (rows, stamp(&(id, draft.to_string(), card.name(), q.text)), Box::new(move |s| {
                s.drop_draft(id)?;
                done("Draft thrown away. The answer is as it was.", json!({ "question_id": id }))
            }))
        }
        "card.delete_events" => {
            let found = ids.iter().map(|id| at(format!("Date {id}"), s.event(*id))).collect::<Done<Vec<_>>>()?;
            let when = |e: &store::Event| [Some(e.date.as_str()), e.time.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
            let lines: Vec<String> = found.iter().map(|(e, card)| format!("{} · {} · {}", card.name(), e.title, when(e))).collect();
            let mark = stamp(&found.iter().map(|(e, card)| (e, card.name())).collect::<Vec<_>>());
            (vec![count, (say.t("card.events"), say.some(&lines))], mark, Box::new(move |s| {
                let removed = ids.iter().map(|id| s.delete_event(*id)).collect::<Done<Vec<_>>>()?;
                done(format!("{} dates removed.", removed.len()), json!({ "removed": removed }))
            }))
        }
        "card.delete_experiences" => {
            let found = ids.iter().map(|id| at(format!("Experience {id}"), s.experience(*id))).collect::<Done<Vec<_>>>()?;
            let lines: Vec<String> = found.iter().map(|e| e.title.clone()).collect();
            (vec![count, (say.t("card.experiences"), say.some(&lines))], stamp(&found), Box::new(move |s| {
                let removed = s.delete_experiences(&ids)?;
                done(format!("{} experiences removed.", removed.len()), json!({ "ids": ids }))
            }))
        }
        "card.purge_cards" => {
            let found = cards(s, &ids, true)?;
            let of = found.iter().map(|c| Ok((s.questions(Some(c.id))?, s.events(Some(c.id))?))).collect::<Done<Vec<_>>>()?;
            let lines: Vec<String> = found.iter().map(Card::name).collect();
            (vec![count, (say.t("card.cards"), say.some(&lines))], stamp(&(found, of)), Box::new(move |s| done(format!("{} applications removed for good.", s.purge(&ids)?), json!({ "ids": ids }))))
        }
        _ => {
            let n = sample::count(s)?;
            if n == (0, 0) {
                return Err(tell("There is no sample to remove.").into());
            }
            let rows = vec![(say.t("card.sample_cards"), n.0.to_string()), (say.t("card.sample_experiences"), n.1.to_string())];
            (rows, stamp(&n), Box::new(|s| done("Sample removed.", json!({ "n": sample::clear(s)? }))))
        }
    };
    Ok(Plan { title: say.t(title), rows, stamp, work })
}
