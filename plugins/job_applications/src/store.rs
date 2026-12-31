//! The rows and every change of them, for the screen and the tools alike. What a value may be is checked here and nowhere else.
use crate::rpc::{Fault, Out, USER_ERROR, user};
use crate::{count, day, db, posting};
use chrono::{Duration, NaiveDateTime};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, Row, params};
use serde_json::{Map, Value, json};

pub const STAGES: [&str; 11] =
    ["writing", "submitted", "doc_pass", "first_pass", "second_pass", "final_pass", "missed", "doc_fail", "first_fail", "second_fail", "final_fail"];
pub const EMPLOYMENTS: [&str; 4] = ["new", "intern", "experienced", "contract"];
pub const DEADLINES: [&str; 4] = ["date", "always", "until_filled", "unknown"];
pub const UNITS: [&str; 4] = ["chars", "bytes2", "bytes3", "words"];
pub const KINDS: [&str; 4] = ["result", "test", "interview", "other"];

pub const NAME_TOP: usize = 60;
pub const MEMO_TOP: usize = 5_000;
pub const WANTS_TOP: usize = 5;
pub const QUESTION_TOP: usize = 1_000;
pub const LIMIT_TOP: i64 = 20_000;
pub const ANSWER_TOP: usize = 20_000;
/// Questions of one card, and dates of one card.
pub const PER_CARD: usize = 20;
pub const EVENT_TOP: usize = 40;
pub const NOTE_TOP: usize = 200;
pub const PERIOD_TOP: usize = 30;
pub const BODY_TOP: usize = 3_000;
pub const TAGS_TOP: usize = 5;
pub const TAG_TOP: usize = 20;
pub const CARDS_AT_ONCE: usize = 20;
pub const EXPERIENCES_AT_ONCE: usize = 50;
const TITLE_FROM_BODY: usize = 20;
const HISTORY_KEPT: usize = 30;
const HISTORY_GAP: Duration = Duration::minutes(5);
pub const TRASH_DAYS: i64 = 30;

/// Why a change did not happen.
#[derive(Debug)]
pub enum Stop {
    Fault(Fault),
    /// The answer to give in place of the result: somebody else changed or removed the row.
    Reply(Value),
}

pub type Done<T> = Result<T, Stop>;

impl From<Fault> for Stop {
    fn from(f: Fault) -> Self {
        Stop::Fault(f)
    }
}

impl From<rusqlite::Error> for Stop {
    fn from(e: rusqlite::Error) -> Self {
        Stop::Fault(e.into())
    }
}

/// A key for the screen and a sentence for an assistant, in one message. `key_of` and `said_of` take them apart.
pub fn bad(key: &str, said: impl Into<String>) -> Fault {
    Fault(USER_ERROR, format!("{key}#{}", said.into()))
}

pub fn key_of(f: &Fault) -> &str {
    f.1.split('#').next().unwrap_or_default()
}

pub fn said_of(f: &Fault) -> Option<&str> {
    f.1.split_once('#').filter(|(key, _)| key.starts_with("error.")).map(|(_, said)| said)
}

fn gone(how: &str) -> Stop {
    Stop::Reply(json!({ "gone": how }))
}

#[derive(Debug, Clone, Hash)]
pub struct Card {
    pub id: i64,
    pub rev: i64,
    pub company: String,
    pub role: String,
    pub employment: Option<String>,
    pub stage: String,
    pub stage_at: String,
    pub deadline_kind: String,
    pub deadline_date: Option<String>,
    pub deadline_time: Option<String>,
    pub memo: String,
    pub wants: Vec<String>,
    pub source_id: Option<i64>,
    pub trashed_at: Option<String>,
    pub sample: bool,
    pub created_at: String,
}

const CARD: &str = "SELECT id, rev, company, role, employment, stage, stage_at, deadline_kind, deadline_date, deadline_time, memo, wants, source_id, trashed_at, sample, created_at FROM cards";

fn words(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

fn card_row(r: &Row) -> rusqlite::Result<Card> {
    Ok(Card {
        id: r.get(0)?,
        rev: r.get(1)?,
        company: r.get(2)?,
        role: r.get(3)?,
        employment: r.get(4)?,
        stage: r.get(5)?,
        stage_at: r.get(6)?,
        deadline_kind: r.get(7)?,
        deadline_date: r.get(8)?,
        deadline_time: r.get(9)?,
        memo: r.get(10)?,
        wants: words(&r.get::<_, String>(11)?),
        source_id: r.get(12)?,
        trashed_at: r.get(13)?,
        sample: r.get(14)?,
        created_at: r.get(15)?,
    })
}

impl Card {
    /// What a person can change of it, under the names the calls use.
    pub fn values(&self) -> Value {
        json!({ "company": self.company, "role": self.role, "employment": self.employment, "memo": self.memo, "wants": self.wants,
            "deadline": { "kind": self.deadline_kind, "date": self.deadline_date, "time": self.deadline_time } })
    }

    pub fn stopped(&self) -> bool {
        self.stage == "missed" || self.stage.ends_with("_fail")
    }

    pub fn over(&self) -> bool {
        self.stopped() || self.stage == "final_pass"
    }

    /// `company` or `company · role`.
    pub fn name(&self) -> String {
        if self.role.is_empty() { self.company.clone() } else { format!("{} · {}", self.company, self.role) }
    }
}

#[derive(Debug, Clone, Hash)]
pub struct Question {
    pub id: i64,
    pub rev: i64,
    pub card_id: i64,
    pub text: String,
    pub most: Option<i64>,
    pub unit: String,
    pub spaces: bool,
    pub answer: String,
}

const QUESTION: &str = "SELECT id, rev, card_id, text, most, unit, spaces, answer FROM questions";

fn question_row(r: &Row) -> rusqlite::Result<Question> {
    Ok(Question { id: r.get(0)?, rev: r.get(1)?, card_id: r.get(2)?, text: r.get(3)?, most: r.get(4)?, unit: r.get(5)?, spaces: r.get(6)?, answer: r.get(7)? })
}

impl Question {
    pub fn limit(&self) -> Value {
        json!({ "limit": self.most, "unit": self.unit, "spaces": self.spaces })
    }

    pub fn count(&self, text: &str) -> i64 {
        count::count(text, &self.unit, self.spaces)
    }

    pub fn over(&self, text: &str) -> i64 {
        self.most.map_or(0, |most| (self.count(text) - most).max(0))
    }

    pub fn status(&self) -> &'static str {
        count::status(&self.answer, self.most, &self.unit, self.spaces)
    }
}

#[derive(Debug, Clone, Hash)]
pub struct Event {
    pub id: i64,
    pub rev: i64,
    pub card_id: i64,
    pub title: String,
    pub kind: String,
    pub date: String,
    pub time: Option<String>,
    pub note: String,
}

const EVENT: &str = "SELECT id, rev, card_id, title, kind, date, time, note FROM events";

fn event_row(r: &Row) -> rusqlite::Result<Event> {
    Ok(Event { id: r.get(0)?, rev: r.get(1)?, card_id: r.get(2)?, title: r.get(3)?, kind: r.get(4)?, date: r.get(5)?, time: r.get(6)?, note: r.get(7)? })
}

impl Event {
    pub fn values(&self) -> Value {
        json!({ "title": self.title, "kind": self.kind, "date": self.date, "time": self.time, "note": self.note })
    }
}

#[derive(Debug, Clone, Hash)]
pub struct Experience {
    pub id: i64,
    pub rev: i64,
    pub title: String,
    pub period: String,
    pub body: String,
    pub tags: Vec<String>,
    pub sample: bool,
    pub updated_at: String,
    /// The plugin and the row it was taken from.
    pub from: Option<(String, String)>,
}

const EXPERIENCE: &str = "SELECT id, rev, title, period, body, tags, sample, updated_at, from_plugin, from_id FROM experiences";

fn experience_row(r: &Row) -> rusqlite::Result<Experience> {
    Ok(Experience {
        id: r.get(0)?,
        rev: r.get(1)?,
        title: r.get(2)?,
        period: r.get(3)?,
        body: r.get(4)?,
        tags: words(&r.get::<_, String>(5)?),
        sample: r.get(6)?,
        updated_at: r.get(7)?,
        from: r.get::<_, Option<String>>(8)?.zip(r.get(9)?),
    })
}

impl Experience {
    pub fn from(&self) -> Value {
        self.from.as_ref().map_or(Value::Null, |(plugin, id)| json!({ "plugin": plugin, "id": id }))
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "rev": self.rev, "title": self.title, "period": self.period, "body": self.body, "tags": self.tags, "sample": self.sample, "updated_at": self.updated_at, "from": self.from() })
    }
}

fn given(k: &str, v: &Value) -> Out<String> {
    match v {
        Value::Null => Ok(String::new()),
        Value::String(s) => Ok(s.replace("\r\n", "\n").replace('\r', "\n")),
        _ => Err(bad("error.failed", format!("`{k}` must be a text"))),
    }
}

fn block(k: &str, v: &Value, top: usize) -> Out<String> {
    let text = given(k, v)?;
    if text.chars().count() > top { Err(bad("error.too_long", format!("`{k}` can have at most {top} characters"))) } else { Ok(text) }
}

fn line(k: &str, v: &Value, top: usize) -> Out<String> {
    block(k, &json!(given(k, v)?.split_whitespace().collect::<Vec<_>>().join(" ")), top)
}

fn choice(k: &str, v: &Value, of: &[&str], or: &str) -> Out<String> {
    match v.as_str().filter(|s| !s.is_empty()) {
        Some(s) if of.contains(&s) => Ok(s.into()),
        None if v.is_null() || v == "" => Ok(or.into()),
        _ => Err(bad("error.failed", format!("`{k}` must be one of: {}", of.join(", ")))),
    }
}

/// Short lines, without the empty ones and repeats.
fn lines(k: &str, v: &Value, most: usize, top: usize) -> Out<Vec<String>> {
    let given = match v {
        Value::Null => &vec![],
        Value::Array(a) => a,
        _ => return Err(bad("error.failed", format!("`{k}` must be a list of texts"))),
    };
    let mut all: Vec<String> = vec![];
    for x in given {
        let x = line(k, x, top)?;
        if !x.is_empty() && !all.contains(&x) {
            all.push(x);
        }
    }
    if all.len() > most { Err(bad("error.too_many", format!("`{k}` can have at most {most} entries"))) } else { Ok(all) }
}

fn date(v: &Value) -> Out<String> {
    v.as_str().and_then(day::read).map(day::write).ok_or_else(|| bad("error.date", "`date` must be a real day as YYYY-MM-DD, from 2000 to 2099"))
}

fn time(v: &Value) -> Out<Option<String>> {
    match v.as_str().filter(|s| !s.is_empty()) {
        Some(s) if day::read_time(s).is_some() => Ok(Some(s.into())),
        None if v.is_null() || v == "" => Ok(None),
        _ => Err(bad("error.date", "`time` must be HH:MM from 00:00 to 23:59, or null")),
    }
}

fn unknown(k: &str) -> Fault {
    bad("error.failed", format!("`{k}` cannot be changed here"))
}

fn deadline(v: &Value) -> Out<Value> {
    let kind = choice("deadline.kind", &v["kind"], &DEADLINES, if v["date"].is_string() { "date" } else { "unknown" })?;
    let (date, time) = if kind == "date" { (Some(date(&v["date"])?), time(&v["time"])?) } else { (None, None) };
    Ok(json!({ "kind": kind, "date": date, "time": time }))
}

fn limit(v: &Value) -> Out<Value> {
    let wrong = || bad("error.limit", format!("`limit` must be a whole number from 1 to {LIMIT_TOP}, or null for no limit"));
    let most = match &v["limit"] {
        Value::Null => None,
        n if *n == 0 || n == "" => None,
        n => Some(n.as_i64().filter(|n| (1..=LIMIT_TOP).contains(n)).ok_or_else(wrong)?),
    };
    let spaces = if v["spaces"].is_null() { true } else { v["spaces"].as_bool().ok_or_else(|| bad("error.failed", "`spaces` must be true or false"))? };
    Ok(json!({ "limit": most, "unit": choice("unit", &v["unit"], &UNITS, "chars")?, "spaces": spaces }))
}

fn card_value(k: &str, v: &Value) -> Out<Value> {
    Ok(match k {
        "company" => json!(Some(line(k, v, NAME_TOP)?).filter(|s| !s.is_empty()).ok_or_else(|| bad("error.company", "`company` is needed"))?),
        "role" => json!(line(k, v, NAME_TOP)?),
        "employment" => json!(Some(choice(k, v, &EMPLOYMENTS, "")?).filter(|s| !s.is_empty())),
        "memo" => json!(block(k, v, MEMO_TOP)?),
        "wants" => json!(lines(k, v, WANTS_TOP, NAME_TOP)?),
        "deadline" => deadline(v)?,
        _ => return Err(unknown(k)),
    })
}

fn question_value(k: &str, v: &Value) -> Out<Value> {
    let wrong = || bad("error.question_text", format!("`text` of a question must have 1 to {QUESTION_TOP} characters"));
    match k {
        "text" => Ok(json!(Some(given(k, v)?.trim().to_string()).filter(|s| !s.is_empty() && s.chars().count() <= QUESTION_TOP).ok_or_else(wrong)?)),
        "limit" => limit(v),
        _ => Err(unknown(k)),
    }
}

fn answer_text(v: &Value) -> Out<String> {
    let text = given("text", v)?;
    if text.chars().count() > ANSWER_TOP { Err(bad("error.answer_long", format!("An answer can have at most {ANSWER_TOP} characters"))) } else { Ok(text) }
}

fn event_value(k: &str, v: &Value) -> Out<Value> {
    Ok(match k {
        "title" => json!(Some(line(k, v, EVENT_TOP)?).filter(|s| !s.is_empty()).ok_or_else(|| bad("error.event_title", "`title` of a date is needed"))?),
        "kind" => json!(choice(k, v, &KINDS, "other")?),
        "date" => json!(date(v)?),
        "time" => json!(time(v)?),
        "note" => json!(block(k, v, NOTE_TOP)?.trim()),
        _ => return Err(unknown(k)),
    })
}

fn experience_value(k: &str, v: &Value) -> Out<Value> {
    Ok(match k {
        "title" => json!(line(k, v, NAME_TOP)?),
        "period" => json!(line(k, v, PERIOD_TOP)?),
        "body" => {
            let text = given(k, v)?;
            if text.trim().is_empty() || text.chars().count() > BODY_TOP {
                return Err(bad("error.body", format!("`body` of an experience must have 1 to {BODY_TOP} characters")));
            }
            json!(text)
        }
        "tags" => {
            let plain = |t: &Value| t.as_str().map_or(t.clone(), |s| json!(s.trim().trim_start_matches('#')));
            json!(lines(k, &v.as_array().map_or(v.clone(), |a| a.iter().map(plain).collect()), TAGS_TOP, TAG_TOP)?)
        }
        _ => return Err(unknown(k)),
    })
}

fn title_of(body: &str) -> String {
    let short: String = body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE_FROM_BODY).collect();
    short.trim_end().into()
}

/// Columns of a value that the calls treat as one.
fn columns(k: &str, v: &Value) -> Vec<(&'static str, Value)> {
    let of = |names: &[(&'static str, &str)]| names.iter().map(|(column, k)| (*column, v[*k].clone())).collect();
    match k {
        "deadline" => of(&[("deadline_kind", "kind"), ("deadline_date", "date"), ("deadline_time", "time")]),
        "limit" => of(&[("most", "limit"), ("unit", "unit"), ("spaces", "spaces")]),
        _ => ["company", "role", "employment", "memo", "wants", "text", "title", "kind", "date", "time", "note", "period", "body", "tags"]
            .into_iter()
            .filter(|column| *column == k)
            .map(|column| (column, v.clone()))
            .collect(),
    }
}

fn sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => Sql::Integer(n.as_i64().unwrap_or(0)),
        Value::String(s) => Sql::Text(s.clone()),
        _ => Sql::Text(v.to_string()),
    }
}

pub fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

/// Each id once, in the order given.
pub fn ids(v: &Value) -> Vec<i64> {
    let mut all = vec![];
    for id in v.as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !all.contains(&id) {
            all.push(id);
        }
    }
    all
}

/// Experiences out of a pasted text: one for each block, the first line its title.
pub fn split(text: &str) -> Vec<Value> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut blocks: Vec<Vec<&str>> = vec![vec![]];
    for l in text.lines() {
        if l.trim().is_empty() {
            blocks.push(vec![]);
        } else if let Some(b) = blocks.last_mut() {
            b.push(l.trim_end());
        }
    }
    let row = |b: Vec<&str>| {
        let title = b[0].trim();
        if b.len() == 1 || title.chars().count() > NAME_TOP { json!({ "title": "", "body": b.join("\n") }) } else { json!({ "title": title, "body": b[1..].join("\n") }) }
    };
    blocks.into_iter().filter(|b| !b.is_empty()).map(row).collect()
}

/// The data at one moment, inside one transaction.
pub struct Store<'a> {
    pub c: &'a Connection,
    pub now: NaiveDateTime,
}

impl Store<'_> {
    fn stamp(&self) -> String {
        day::write_moment(self.now)
    }

    pub fn card(&self, id: i64) -> Done<Card> {
        db::one(self.c, &format!("{CARD} WHERE id = ?1"), [id], card_row)?.ok_or_else(|| gone("deleted"))
    }

    pub fn open_card(&self, id: i64) -> Done<Card> {
        let card = self.card(id)?;
        if card.trashed_at.is_some() { Err(gone("trash")) } else { Ok(card) }
    }

    pub fn cards(&self) -> Out<Vec<Card>> {
        Ok(db::all(self.c, &format!("{CARD} WHERE trashed_at IS NULL ORDER BY id DESC"), [], card_row)?)
    }

    pub fn trashed(&self) -> Out<Vec<Card>> {
        Ok(db::all(self.c, &format!("{CARD} WHERE trashed_at IS NOT NULL ORDER BY trashed_at DESC, id DESC"), [], card_row)?)
    }

    pub fn days_left(&self, card: &Card) -> i64 {
        let on = card.trashed_at.as_deref().and_then(day::read_moment).unwrap_or(self.now);
        TRASH_DAYS - (self.now.date() - on.date()).num_days()
    }

    pub fn source(&self, card: &Card) -> Out<Option<String>> {
        Ok(db::one(self.c, "SELECT text FROM sources WHERE id = ?1", [card.source_id], |r| r.get(0))?)
    }

    /// Of one card, or of every card.
    pub fn questions(&self, card: Option<i64>) -> Out<Vec<Question>> {
        Ok(match card {
            Some(id) => db::all(self.c, &format!("{QUESTION} WHERE card_id = ?1 ORDER BY pos, id"), [id], question_row)?,
            None => db::all(self.c, &format!("{QUESTION} ORDER BY card_id, pos, id"), [], question_row)?,
        })
    }

    pub fn question(&self, id: i64) -> Done<(Question, Card)> {
        let q = db::one(self.c, &format!("{QUESTION} WHERE id = ?1"), [id], question_row)?.ok_or_else(|| gone("deleted"))?;
        let card = self.open_card(q.card_id)?;
        Ok((q, card))
    }

    pub fn events(&self, card: Option<i64>) -> Out<Vec<Event>> {
        Ok(match card {
            Some(id) => db::all(self.c, &format!("{EVENT} WHERE card_id = ?1"), [id], event_row)?,
            None => db::all(self.c, EVENT, [], event_row)?,
        })
    }

    pub fn event(&self, id: i64) -> Done<(Event, Card)> {
        let e = db::one(self.c, &format!("{EVENT} WHERE id = ?1"), [id], event_row)?.ok_or_else(|| gone("deleted"))?;
        let card = self.open_card(e.card_id)?;
        Ok((e, card))
    }

    pub fn experiences(&self) -> Out<Vec<Experience>> {
        Ok(db::all(self.c, &format!("{EXPERIENCE} ORDER BY updated_at DESC, id DESC"), [], experience_row)?)
    }

    pub fn experience(&self, id: i64) -> Done<Experience> {
        db::one(self.c, &format!("{EXPERIENCE} WHERE id = ?1"), [id], experience_row)?.ok_or_else(|| gone("deleted"))
    }

    /// After a change of a card or of what belongs to it. `by_person`: it is no longer a sample.
    fn touch(&self, card: i64, by_person: bool) -> Out<()> {
        self.c.execute("UPDATE cards SET batch = '', updated_at = ?2, sample = sample AND NOT ?3 WHERE id = ?1", params![card, self.stamp(), by_person])?;
        Ok(db::bump(self.c)?)
    }

    /// Writes the fields of `args.set` that nobody else changed since `args.base`, or none of them. Says whether anything changed.
    fn edit(&self, table: &str, id: i64, now: &Value, args: &Value, value: fn(&str, &Value) -> Out<Value>) -> Done<bool> {
        let (mut new, mut clash) = (vec![], Map::new());
        for (k, v) in args["set"].as_object().into_iter().flatten() {
            let v = value(k, v)?;
            if v == now[k] {
                continue;
            }
            if args["force"] != true && value(k, &args["base"][k]).ok().as_ref() != Some(&now[k]) {
                clash.insert(k.clone(), now[k].clone());
            }
            new.extend(columns(k, &v));
        }
        if !clash.is_empty() {
            return Err(Stop::Reply(json!({ "conflict": clash })));
        }
        for (column, v) in &new {
            self.c.execute(&format!("UPDATE {table} SET {column} = ?2 WHERE id = ?1"), params![id, sql(v)])?;
        }
        if !new.is_empty() {
            self.c.execute(&format!("UPDATE {table} SET rev = rev + 1 WHERE id = ?1"), [id])?;
        }
        Ok(!new.is_empty())
    }

    fn insert_card(&self, card: &Value, batch: &str, source: Option<i64>) -> Out<i64> {
        let v = |k: &str| card_value(k, &card[k]);
        let d = v("deadline")?;
        let stage = choice("stage", &card["stage"], &STAGES, "writing")?;
        let row = [v("company")?, v("role")?, v("employment")?, json!(stage), json!(self.stamp()), d["kind"].clone(), d["date"].clone(), d["time"].clone(), v("memo")?, v("wants")?];
        let mut values: Vec<Sql> = row.iter().map(sql).collect();
        values.extend([source.map_or(Sql::Null, Sql::Integer), Sql::Text(batch.into())]);
        self.c.execute(
            "INSERT INTO cards (company, role, employment, stage, stage_at, deadline_kind, deadline_date, deadline_time, memo, wants, source_id, batch, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?5, ?5)",
            rusqlite::params_from_iter(values),
        )?;
        let id = self.c.last_insert_rowid();
        self.insert_questions(id, list(card, "questions"))?;
        for e in list(card, "events") {
            self.insert_event(id, e, None)?;
        }
        Ok(id)
    }

    fn insert_questions(&self, card: i64, rows: &[Value]) -> Out<Vec<i64>> {
        let there = db::count(self.c, "SELECT count(*) FROM questions WHERE card_id = ?1", [card])? as usize;
        if there + rows.len() > PER_CARD {
            return Err(bad("error.too_many_questions", format!("A card can have at most {PER_CARD} questions")));
        }
        let mut made = vec![];
        for q in rows {
            let (text, most, answer) = (question_value("text", &q["text"])?, limit(q)?, answer_text(&q["answer"])?);
            self.c.execute(
                "INSERT INTO questions (card_id, pos, text, most, unit, spaces, answer, updated_at)
                 VALUES (?1, (SELECT coalesce(max(pos), 0) + 1 FROM questions WHERE card_id = ?1), ?2, ?3, ?4, ?5, ?6, ?7)",
                params![card, sql(&text), sql(&most["limit"]), sql(&most["unit"]), sql(&most["spaces"]), answer, self.stamp()],
            )?;
            made.push(self.c.last_insert_rowid());
        }
        Ok(made)
    }

    fn insert_event(&self, card: i64, e: &Value, id: Option<i64>) -> Out<i64> {
        if db::count(self.c, "SELECT count(*) FROM events WHERE card_id = ?1", [card])? as usize >= PER_CARD {
            return Err(bad("error.too_many_events", format!("A card can have at most {PER_CARD} dates")));
        }
        let v = |k: &str| event_value(k, &e[k]).map(|v| sql(&v));
        self.c.execute(
            "INSERT INTO events (id, card_id, title, kind, date, time, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, card, v("title")?, v("kind")?, v("date")?, v("time")?, v("note")?],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    /// Keeps the posting cards are made from. `None` for an empty one.
    pub fn add_source(&self, text: &str) -> Done<Option<i64>> {
        let text = text.trim_end();
        if text.trim().is_empty() {
            return Ok(None);
        }
        self.c.execute("INSERT INTO sources (text) VALUES (?1)", [block("source", &json!(text), posting::TEXT_TOP)?])?;
        Ok(Some(self.c.last_insert_rowid()))
    }

    pub fn add_card(&self, card: &Value, source: Option<i64>) -> Done<i64> {
        let id = self.insert_card(card, "", source)?;
        db::bump(self.c)?;
        Ok(id)
    }

    /// Cards of `given` that are kept already, by company and role: `n` counts from 1.
    pub fn already(&self, given: &[Value]) -> Out<Vec<Value>> {
        let kept: Vec<posting::Kept> = self.cards()?.into_iter().map(|c| (c.id, c.company, c.role)).collect();
        let mut cards: Vec<Value> = given.iter().map(|c| json!({ "company": c["company"], "role": c["role"], "same": null, "on": true })).collect();
        posting::same_as(&mut cards, &kept);
        let same = |(n, c): (usize, &Value)| {
            let (id, company, role) = kept.iter().find(|k| c["same"] == k.0)?;
            Some(json!({ "n": n + 1, "id": id, "company": company, "role": role }))
        };
        Ok(cards.iter().enumerate().filter_map(same).collect())
    }

    /// Saves the cards of a preview that are on, all or none.
    pub fn save_cards(&self, given: &[Value], source: &str, allow_same: bool) -> Done<Value> {
        let on: Vec<Value> = given
            .iter()
            .filter(|c| c["on"] != false)
            .map(|c| {
                let mut card = c.clone();
                if card.is_object() && card["deadline"].is_null() {
                    card["deadline"] = json!({ "kind": c["deadline_kind"], "date": c["deadline_date"], "time": c["deadline_time"] });
                }
                card
            })
            .collect();
        if on.is_empty() {
            return Err(user("error.nothing").into());
        }
        if on.len() > CARDS_AT_ONCE {
            return Err(bad("error.too_many", format!("At most {CARDS_AT_ONCE} cards at once")).into());
        }
        let same = if allow_same { vec![] } else { self.already(&on)? };
        if !same.is_empty() {
            return Err(Stop::Reply(json!({ "same": same })));
        }
        let source = self.add_source(source)?;
        // The number of cards at the end tells `undo` whether one of them has left the batch.
        let batch = format!("{}-{}", day::batch(), on.len());
        let ids = on.iter().map(|c| self.insert_card(c, &batch, source)).collect::<Out<Vec<i64>>>()?;
        db::bump(self.c)?;
        Ok(json!({ "ids": ids, "batch": batch }))
    }

    pub fn undo(&self, batch: &str) -> Done<usize> {
        let found = db::all(self.c, "SELECT id FROM cards WHERE batch = ?1 AND batch <> ''", [batch], |r| r.get(0))?;
        if found.is_empty() || batch.rsplit('-').next() != Some(&found.len().to_string()) {
            return Err(user("error.changed").into());
        }
        Ok(self.erase(&found)?)
    }

    pub fn update_card(&self, id: i64, args: &Value) -> Done<()> {
        let card = self.open_card(id)?;
        if self.edit("cards", id, &card.values(), args, card_value)? {
            self.touch(id, true)?;
        }
        Ok(())
    }

    /// `to` is a stage, or `stopped` for the one that follows from the stage now. A `from` that is no longer so moves nothing.
    pub fn set_stage(&self, id: i64, from: Option<&str>, to: &str) -> Done<Value> {
        let card = self.open_card(id)?;
        if from.is_some_and(|f| f != card.stage) {
            return Err(Stop::Reply(json!({ "moved": card.stage })));
        }
        let to = match (to, card.stage.as_str()) {
            ("stopped", "writing") => "missed",
            ("stopped", "submitted") => "doc_fail",
            ("stopped", "doc_pass") => "first_fail",
            ("stopped", "first_pass") => "second_fail",
            ("stopped", "second_pass" | "final_pass") => "final_fail",
            ("stopped", stopped) => stopped,
            (to, _) if STAGES.contains(&to) => to,
            _ => return Err(bad("error.failed", format!("`stage` must be one of: {}, stopped", STAGES.join(", "))).into()),
        };
        if to != card.stage {
            self.write_stage(id, to, &self.stamp())?;
        }
        let left = self.questions(Some(id))?.iter().filter(|q| q.status() != "done").count();
        Ok(json!({ "stage": to, "was": { "stage": card.stage, "stage_at": card.stage_at }, "left": left }))
    }

    fn write_stage(&self, id: i64, stage: &str, at: &str) -> Out<()> {
        self.c.execute("UPDATE cards SET stage = ?2, stage_at = ?3, rev = rev + 1 WHERE id = ?1", params![id, stage, at])?;
        self.touch(id, false)
    }

    pub fn unset_stage(&self, id: i64, stage: &str, was: &Value) -> Done<()> {
        let (before, at) = (was["stage"].as_str().unwrap_or_default(), was["stage_at"].as_str().unwrap_or_default());
        match self.open_card(id) {
            Ok(card) if card.stage == stage && STAGES.contains(&before) && day::read_moment(at).is_some() => Ok(self.write_stage(id, before, at)?),
            Err(Stop::Fault(f)) => Err(f.into()),
            _ => Err(user("error.changed").into()),
        }
    }

    pub fn trash(&self, ids: &[i64]) -> Out<usize> {
        self.mark(ids, "UPDATE cards SET trashed_at = ?2, rev = rev + 1 WHERE id = ?1 AND trashed_at IS NULL AND ?2 <> ''")
    }

    pub fn restore(&self, ids: &[i64]) -> Out<usize> {
        self.mark(ids, "UPDATE cards SET trashed_at = NULL, rev = rev + 1 WHERE id = ?1 AND trashed_at IS NOT NULL AND ?2 <> ''")
    }

    fn mark(&self, ids: &[i64], change: &str) -> Out<usize> {
        let mut n = 0;
        for id in ids {
            if self.c.execute(change, params![id, self.stamp()])? > 0 {
                self.touch(*id, false)?;
                n += 1;
            }
        }
        Ok(n)
    }

    /// Only cards in the trash.
    pub fn purge(&self, ids: &[i64]) -> Out<usize> {
        let there: Vec<i64> = self.trashed()?.iter().map(|c| c.id).filter(|id| ids.contains(id)).collect();
        self.erase(&there)
    }

    pub fn expired(&self) -> Out<Vec<i64>> {
        Ok(self.trashed()?.iter().filter(|c| self.days_left(c) <= 0).map(|c| c.id).collect())
    }

    /// Cards with everything of theirs, and the postings that no card came from any more.
    pub fn erase(&self, ids: &[i64]) -> Out<usize> {
        for id in ids {
            self.c.execute("DELETE FROM cards WHERE id = ?1", [id])?;
        }
        if !ids.is_empty() {
            self.c.execute("DELETE FROM sources WHERE id NOT IN (SELECT source_id FROM cards WHERE source_id IS NOT NULL)", [])?;
            db::bump(self.c)?;
        }
        Ok(ids.len())
    }

    pub fn add_questions(&self, card: i64, rows: &[Value]) -> Done<Vec<i64>> {
        self.open_card(card)?;
        if rows.is_empty() {
            return Err(user("error.nothing").into());
        }
        let made = self.insert_questions(card, rows)?;
        self.touch(card, true)?;
        Ok(made)
    }

    pub fn update_question(&self, id: i64, args: &Value) -> Done<()> {
        let (q, card) = self.question(id)?;
        if self.edit("questions", id, &json!({ "text": q.text, "limit": q.limit() }), args, question_value)? {
            self.touch(card.id, true)?;
        }
        Ok(())
    }

    /// Puts the questions of a card in this order.
    pub fn order_questions(&self, card: i64, order: &[i64]) -> Out<()> {
        for (n, id) in order.iter().enumerate() {
            self.c.execute("UPDATE questions SET pos = ?3 WHERE id = ?1 AND card_id = ?2", params![id, card, n as i64 + 1])?;
        }
        self.touch(card, true)
    }

    pub fn move_question(&self, id: i64, by: i64) -> Done<()> {
        let (_, card) = self.question(id)?;
        let mut order: Vec<i64> = self.questions(Some(card.id))?.iter().map(|q| q.id).collect();
        let from = order.iter().position(|x| *x == id).unwrap_or(0);
        if let Some(to) = from.checked_add_signed(by.signum() as isize).filter(|to| *to < order.len() && *to != from) {
            order.swap(from, to);
            self.order_questions(card.id, &order)?;
        }
        Ok(())
    }

    pub fn delete_question(&self, id: i64) -> Done<()> {
        let (_, card) = self.question(id)?;
        self.c.execute("DELETE FROM questions WHERE id = ?1", [id])?;
        Ok(self.touch(card.id, true)?)
    }

    fn write_answer(&self, q: &Question, text: &str, by_person: bool) -> Out<()> {
        self.c.execute("UPDATE questions SET answer = ?2, rev = rev + 1, updated_at = ?3 WHERE id = ?1", params![q.id, text, self.stamp()])?;
        self.touch(q.card_id, by_person)
    }

    fn last_kept(&self, question: i64) -> Out<Option<(String, String)>> {
        Ok(db::one(self.c, "SELECT at, answer FROM history WHERE question_id = ?1 ORDER BY id DESC LIMIT 1", [question], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    /// Keeps a text in the history of the question, unless it is blank or the last one kept.
    fn keep(&self, question: i64, why: &str, text: &str) -> Out<bool> {
        if text.trim().is_empty() || self.last_kept(question)?.is_some_and(|(_, last)| last == text) {
            return Ok(false);
        }
        self.c.execute("INSERT INTO history (question_id, at, why, answer) VALUES (?1, ?2, ?3, ?4)", params![question, self.stamp(), why, text])?;
        self.c.execute(
            "DELETE FROM history WHERE question_id = ?1 AND id NOT IN (SELECT id FROM history WHERE question_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![question, HISTORY_KEPT as i64],
        )?;
        db::bump(self.c)?;
        Ok(true)
    }

    /// Says whether the text was kept in the history.
    pub fn save_answer(&self, args: &Value) -> Done<bool> {
        let (q, _) = self.question(args["id"].as_i64().unwrap_or(0))?;
        let (text, base) = (answer_text(&args["text"])?, given("base", &args["base"])?);
        let changed = q.answer != text;
        if changed && args["force"] == true {
            self.keep(q.id, "elsewhere", &q.answer)?;
        } else if changed && q.answer != base {
            return Err(Stop::Reply(json!({ "conflict": { "answer": q.answer } })));
        }
        if changed {
            self.write_answer(&q, &text, true)?;
        }
        Ok(match args["why"].as_str() {
            Some("manual") => self.keep(q.id, "manual", &text)?,
            Some("leave") => self.keep(q.id, "auto", &text)?,
            _ => {
                let last = self.last_kept(q.id)?.and_then(|(at, _)| day::read_moment(&at));
                changed && last.is_none_or(|at| self.now - at >= HISTORY_GAP) && self.keep(q.id, "auto", &text)?
            }
        })
    }

    pub fn keep_answer(&self, id: i64, text: &Value) -> Done<bool> {
        let (q, _) = self.question(id)?;
        Ok(self.keep(q.id, "elsewhere", &answer_text(text)?)?)
    }

    /// For an assistant: puts `text` in place of the answer, or after it.
    pub fn put_answer(&self, id: i64, text: &Value, append: bool) -> Done<()> {
        let (q, _) = self.question(id)?;
        let text = after(&q.answer, &answer_text(text)?, append)?;
        if text != q.answer {
            self.keep(q.id, "elsewhere", &q.answer)?;
            self.write_answer(&q, &text, true)?;
        }
        Ok(())
    }

    pub fn history(&self, id: i64) -> Done<Vec<Value>> {
        let (q, _) = self.question(id)?;
        let row = |r: &Row| {
            let text: String = r.get(3)?;
            Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, String>(1)?, "why": r.get::<_, String>(2)?, "count": q.count(&text), "text": text }))
        };
        Ok(db::all(self.c, "SELECT id, at, why, answer FROM history WHERE question_id = ?1 ORDER BY id DESC", [id], row)?)
    }

    pub fn restore_answer(&self, id: i64, history: i64) -> Done<()> {
        let (q, _) = self.question(id)?;
        let old: Option<String> = db::one(self.c, "SELECT answer FROM history WHERE id = ?1 AND question_id = ?2", [history, id], |r| r.get(0))?;
        let old = old.ok_or_else(|| bad("error.gone", format!("The answer has no kept version {history}. Read the card with `history` for its versions")))?;
        if old != q.answer {
            self.keep(q.id, "before_restore", &q.answer)?;
            self.write_answer(&q, &old, true)?;
        }
        Ok(())
    }

    pub fn draft(&self, question: i64) -> Out<Option<Value>> {
        let value: Option<String> = db::one(self.c, "SELECT value FROM drafts WHERE question_id = ?1", [question], |r| r.get(0))?;
        Ok(value.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub fn put_draft(&self, question: i64, value: &Value) -> Out<()> {
        self.c.execute("INSERT INTO drafts (question_id, value) VALUES (?1, ?2) ON CONFLICT (question_id) DO UPDATE SET value = excluded.value", params![question, value.to_string()])?;
        Ok(db::bump(self.c)?)
    }

    pub fn drop_draft(&self, question: i64) -> Out<()> {
        if self.c.execute("DELETE FROM drafts WHERE question_id = ?1", [question])? > 0 {
            db::bump(self.c)?;
        }
        Ok(())
    }

    /// Gives what `unuse_draft` needs to take it back.
    pub fn use_draft(&self, id: i64, append: bool) -> Done<Value> {
        let (q, _) = self.question(id)?;
        let draft = self.draft(id)?.ok_or_else(|| user("error.gone"))?;
        let text = after(&q.answer, &draft_text(&draft), append)?;
        self.keep(id, "before_draft", &q.answer)?;
        self.write_answer(&q, &text, false)?;
        self.drop_draft(id)?;
        Ok(json!({ "answer": q.answer, "put": text, "draft": draft }))
    }

    pub fn unuse_draft(&self, id: i64, undo: &Value) -> Done<()> {
        let (q, _) = self.question(id)?;
        if undo["put"] != q.answer {
            return Err(user("error.changed").into());
        }
        self.write_answer(&q, &answer_text(&undo["answer"])?, false)?;
        if undo["draft"]["paragraphs"].is_array() && self.draft(id)?.is_none() {
            self.put_draft(id, &undo["draft"])?;
        }
        Ok(())
    }

    pub fn add_event(&self, card: i64, event: &Value) -> Done<i64> {
        self.open_card(card)?;
        let id = self.insert_event(card, event, None)?;
        self.touch(card, true)?;
        Ok(id)
    }

    pub fn update_event(&self, id: i64, args: &Value) -> Done<()> {
        let (e, card) = self.event(id)?;
        if self.edit("events", id, &e.values(), args, event_value)? {
            self.touch(card.id, true)?;
        }
        Ok(())
    }

    pub fn delete_event(&self, id: i64) -> Done<Value> {
        let (e, card) = self.event(id)?;
        self.c.execute("DELETE FROM events WHERE id = ?1", [id])?;
        self.touch(card.id, true)?;
        let mut removed = e.values();
        removed["id"] = json!(e.id);
        removed["card_id"] = json!(e.card_id);
        Ok(removed)
    }

    pub fn restore_event(&self, removed: &Value) -> Done<()> {
        let (id, card) = (removed["id"].as_i64(), removed["card_id"].as_i64().unwrap_or(0));
        self.open_card(card)?;
        if db::count(self.c, "SELECT count(*) FROM events WHERE id = ?1", [id])? == 0 {
            self.insert_event(card, removed, id)?;
            self.touch(card, true)?;
        }
        Ok(())
    }

    /// The first row becomes the latest one, so that the list shows them as they were given.
    pub fn add_experiences(&self, rows: &[Value]) -> Done<Vec<i64>> {
        if rows.is_empty() {
            return Err(user("error.nothing").into());
        }
        if rows.len() > EXPERIENCES_AT_ONCE {
            return Err(bad("error.too_many", format!("At most {EXPERIENCES_AT_ONCE} experiences at once")).into());
        }
        let mut made = rows.iter().rev().map(|r| self.insert_experience(None, r)).collect::<Out<Vec<i64>>>()?;
        made.reverse();
        db::bump(self.c)?;
        Ok(made)
    }

    fn insert_experience(&self, id: Option<i64>, row: &Value) -> Out<i64> {
        let v = |k: &str| experience_value(k, &row[k]);
        let (title, body) = (v("title")?, v("body")?);
        let title = if title == "" { json!(title_of(body.as_str().unwrap_or_default())) } else { title };
        self.c.execute(
            "INSERT INTO experiences (id, title, period, body, tags, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![id, sql(&title), sql(&v("period")?), sql(&body), sql(&v("tags")?), self.stamp()],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    pub fn taken(&self, plugin: &str, id: &str) -> Out<bool> {
        Ok(db::count(self.c, "SELECT count(*) FROM experiences WHERE from_plugin = ?1 AND from_id = ?2", [plugin, id])? > 0)
    }

    pub fn mark_from(&self, id: i64, plugin: &str, from: &str) -> Out<()> {
        self.c.execute("UPDATE experiences SET from_plugin = ?2, from_id = ?3 WHERE id = ?1", params![id, plugin, from])?;
        Ok(())
    }

    fn touch_experience(&self, id: i64) -> Out<()> {
        self.c.execute("UPDATE experiences SET updated_at = ?2, sample = 0 WHERE id = ?1", params![id, self.stamp()])?;
        Ok(db::bump(self.c)?)
    }

    pub fn update_experience(&self, id: i64, args: &Value) -> Done<()> {
        let was = self.experience(id)?;
        if self.edit("experiences", id, &was.json(), args, experience_value)? {
            let now = self.experience(id)?;
            if now.title.is_empty() {
                self.c.execute("UPDATE experiences SET title = ?2 WHERE id = ?1", params![id, title_of(&now.body)])?;
            }
            self.touch_experience(id)?;
        }
        Ok(())
    }

    pub fn append_experience(&self, id: i64, text: &str) -> Done<()> {
        let was = self.experience(id)?;
        if text.trim().is_empty() {
            return Err(user("error.nothing").into());
        }
        self.update_experience(id, &json!({ "set": { "body": format!("{}\n{}", was.body.trim_end(), text.trim()) }, "force": true }))
    }

    pub fn delete_experiences(&self, ids: &[i64]) -> Out<Vec<Value>> {
        let mut removed = vec![];
        for id in ids {
            let row = |r: &Row| {
                let mut v = experience_row(r)?.json();
                v["sample_key"] = json!(r.get::<_, Option<String>>(10)?);
                v["created_at"] = json!(r.get::<_, String>(11)?);
                Ok(v)
            };
            let sql = EXPERIENCE.replace(" FROM", ", sample_key, created_at FROM") + " WHERE id = ?1";
            if let Some(v) = db::one(self.c, &sql, [id], row)? {
                self.c.execute("DELETE FROM experiences WHERE id = ?1", [id])?;
                removed.push(v);
            }
        }
        if !removed.is_empty() {
            db::bump(self.c)?;
        }
        Ok(removed)
    }

    pub fn restore_experiences(&self, removed: &[Value]) -> Out<usize> {
        let mut n = 0;
        for v in removed.iter().filter(|v| v["id"].is_i64()) {
            let (id, key) = (v["id"].as_i64(), v["sample_key"].as_str());
            let from = v["from"]["plugin"].as_str().zip(v["from"]["id"].as_str());
            if db::count(self.c, "SELECT count(*) FROM experiences WHERE id = ?1 OR sample_key = ?2", params![id, key])? > 0 || from.map_or(Ok(false), |(plugin, id)| self.taken(plugin, id))? {
                continue;
            }
            self.insert_experience(id, v)?;
            let moment = |k: &str| v[k].as_str().filter(|s| day::read_moment(s).is_some()).map_or_else(|| self.stamp(), String::from);
            self.c.execute(
                "UPDATE experiences SET sample = ?2, sample_key = ?3, rev = ?4, created_at = ?5, updated_at = ?6 WHERE id = ?1",
                params![id, v["sample"] == true, key, v["rev"].as_i64().unwrap_or(1), moment("created_at"), moment("updated_at")],
            )?;
            if let Some((plugin, from)) = from {
                self.mark_from(v["id"].as_i64().unwrap_or(0), plugin, from)?;
            }
            n += 1;
        }
        if n > 0 {
            db::bump(self.c)?;
        }
        Ok(n)
    }
}

pub fn draft_text(draft: &Value) -> String {
    list(draft, "paragraphs").iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n\n")
}

/// `text` alone, or after a blank line under `answer`.
fn after(answer: &str, text: &str, append: bool) -> Out<String> {
    let whole = if append && !answer.trim().is_empty() { format!("{}\n\n{text}", answer.trim_end()) } else { text.into() };
    answer_text(&json!(whole))
}
