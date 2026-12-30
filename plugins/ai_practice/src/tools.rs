//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
//! Right answers and hidden points of questions, tests and stories never leave through here.
use crate::app::{App, Cx};
use crate::db::count;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s, user};
use crate::{files, helper, learn, made, practice, sample, task, test};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const COURSES: &str = "ai_practice_courses";
const UNIT: &str = "ai_practice_unit";
const SESSIONS: &str = "ai_practice_sessions";
const EDIT: &str = "ai_practice_edit";
const MOST: usize = 50;
/// Titles named on a card.
const NAMED: usize = 5;

/// One action of `ai_practice_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    takes: &'static [&'static str],
    /// The model of the app has to answer, so it works only while the app is open.
    model: bool,
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], takes: &'static [&'static str]) -> Act {
    Act { name, does, needs, takes, model: false, asks: false }
}

const fn by_model(act: Act) -> Act {
    Act { model: true, ..act }
}

const fn asking(act: Act) -> Act {
    Act { asks: true, ..act }
}

const ACTS: [Act; 28] = [
    act("enroll", "Puts a course among the user's own.", &["course"], &[]),
    act("leave", "Takes a course out of the user's own. What was done in it stays.", &["course"], &[]),
    act("favorite", "Marks one of the user's courses as a favorite, or not.", &["course", "on"], &[]),
    act("set_order", "Whether the units of a course open only one after another (`on`) or in any order.", &["course", "on"], &[]),
    act("complete_unit", "Finishes a unit of the kind read or steps. When the reading ends with a question, `option` is the user's answer to it.", &["course", "unit"], &["option"]),
    act("save_draft", "Keeps an answer the user is still writing. When there is a draft already, `rev` is its number from ai_practice_unit.", &["course", "unit", "text"], &["rev"]),
    act("submit_task", "Hands in a task: either `text`, or `session`, an ended talk of this task. Grading goes on behind.", &["course", "unit"], &["text", "session"]),
    act("grade_task", "Gives a submission the user's own grade. Without `score`, passed counts as 100.", &["submission", "pass"], &["score", "comment"]),
    by_model(act("regrade_task", "Lets the model grade a submission again.", &["submission"], &[])),
    asking(act("replace_grade", "Changes a grade the user gave: to the given `pass` and `score`, or, without `pass`, to a new one of the model.", &["submission"], &["pass", "score", "comment"])),
    act("set_task_time", "Sets the time of a task. What is left out is taken away: `limit` minutes (1 to 600), `due` day, `due_time`, and `ends`.", &["course", "unit"], &["limit", "due", "due_time", "ends"]),
    act("start_task", "Starts the clock of a task with a time limit, also after it ran out.", &["course", "unit"], &[]),
    act("start_test", "Begins a test, or goes on with the one that is open. Gives the question to answer.", &["course", "unit"], &[]),
    act("answer_test", "Answers the open question of a test. `answer` is an id (one), a list of ids (many, and order from first to last), an object from left ids to right ids (match), or words (blank, short).", &["course", "unit", "answer"], &[]),
    act("start_practice", "Begins a practice. `kind` role, drill or story with a `topic`: the model makes it, look with ai_practice_sessions. Or `course` and `unit` of a task: a talk about it begins at once. Or `session`: a talk that is ready. A talk can begin with a changed `title`, `goals`, `scene`, `me`, `ai` or `prompt`.", &[], &["kind", "topic", "person", "course", "unit", "session", "title", "goals", "scene", "me", "ai", "prompt"]),
    by_model(act("say", "Says something in a talk that is going on. The other side answers behind: look with ai_practice_sessions.", &["session", "text"], &[])),
    act("answer_question", "Answers the open question of a drill with `option`. Without `option`, goes on to the next question.", &["session"], &["option"]),
    by_model(act("choose", "Chooses what to do in the open scene of a story: `option` is 1, 2 or 3.", &["session", "option"], &[])),
    act("end_practice", "Ends a talk or a story. The result is made behind.", &["session"], &[]),
    act("restart_practice", "Begins the same situation again as a new practice.", &["session"], &[]),
    by_model(act("make_course", "Lets the model write a short course: four chapters, six questions and a task. `source` is text it is written from.", &["topic"], &["person", "way", "prefs", "source"])),
    by_model(act("retry_chapter", "Lets the model write a part of a made course again: `part` is 1, 2, 3, 4, quiz, task, or all for what is missing.", &["course", "part"], &[])),
    act("answer_quiz", "Answers question `n` (from 0) of the questions of a made course.", &["course", "n", "option"], &[]),
    by_model(act("ask_helper", "Asks the helper of a unit a question. The answer comes behind: look with ai_practice_unit.", &["course", "unit", "text"], &[])),
    act("load_sample", "Adds made-up records to look around with.", &[], &[]),
    asking(act("delete_course", "Removes a course the model made, with everything done in it.", &["course"], &[])),
    asking(act("delete_practice", "Removes 1 to 50 past practices.", &["sessions"], &[])),
    asking(act("clear_sample", "Removes the made-up records. The user's own stay.", &[], &[])),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// The errors of the screen are locale keys.
fn in_english(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { Fault(e.0, app.env().texts.t("en", &e.1, &[])) } else { e }
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn fields() -> Value {
    let text = |d: &str| json!({ "type": "string", "description": d });
    let whole = |d: &str| json!({ "type": "integer", "description": d });
    json!({
        "course": text("Key of a course, such as c02 or m1, from ai_practice_courses."),
        "unit": text("Key of a unit, such as read, steps, task or test."),
        "on": { "type": "boolean" },
        "option": text("Id of the option."),
        "text": text("The user's own words. Never write them for the user."),
        "rev": whole("Number of the draft that is written over."),
        "session": whole("Id of a practice, from ai_practice_sessions."),
        "submission": whole("Id of something handed in, from ai_practice_unit."),
        "pass": { "type": "boolean" },
        "score": whole("0 to 100"),
        "comment": text("Words of the user about the grade."),
        "limit": whole("Minutes"),
        "due": text("YYYY-MM-DD"),
        "due_time": text("HH:MM. Without it, the end of that day."),
        "ends": { "type": "string", "enum": ["graded", "sent"], "description": "The unit is finished once it is passed (graded), or as soon as something is handed in (sent)." },
        "answer": { "description": "The user's own answer, in the shape the question asks for." },
        "kind": { "type": "string", "enum": ["role", "drill", "story"] },
        "topic": text("In the user's words, up to 2,000 characters."),
        "person": text("The user's job or interest, when the topic should be played or taught in that work."),
        "title": text("A new title."),
        "goals": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 5 },
        "scene": text("What the situation is."),
        "me": text("Who the user is."),
        "ai": text("Who the other side is."),
        "prompt": text("What the other side is told about its part."),
        "way": { "type": "string", "enum": ["brief", "deep", "custom"] },
        "prefs": { "type": "object", "description": "With way custom: aim core|deep, level easy|mid|high, start example|idea, shape text|picture, tone easy|formal, job, extra." },
        "source": text("Text to write the course from."),
        "part": { "type": "string", "enum": ["all", "1", "2", "3", "4", "quiz", "task"] },
        "n": { "type": "integer", "minimum": 0, "maximum": 5 },
        "sessions": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST }
    })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let words = |list: &[&str]| format!("`{}`", list.join("`, `"));
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", words(a.needs)) };
        let takes = if a.takes.is_empty() { String::new() } else { format!(" Takes {}.", words(a.takes)) };
        format!("- `{}`: {}{needs}{takes}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let fields = fields();
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.takes)) {
        props.insert(k.to_string(), fields[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let about = "Changes what the user does in AI Practice, a place to learn how to ask an AI for help at work.\n\
        This is practice for the user: every answer, message and choice has to be what the user said or chose. Never answer, write or choose for them. Do not tell them the right answer of an open question.\n\
        Files cannot be handed in here: the user picks them on the screen.";
    let mut edit = json!({ "name": EDIT, "description": format!("{about}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let read = json!({ "readOnlyHint": true });
    vec![
        json!({ "name": COURSES, "description": "Courses on using AI at work, with how far the user got and their units. Everything is optional.", "annotations": read, "inputSchema": schema(json!({
            "text": { "type": "string", "description": "Words in the title, the introduction, the kind of work or a unit." },
            "cats": { "type": "array", "items": { "type": "string", "enum": ["basics", "mail", "doc", "meeting", "talk", "sheet", "sales", "account", "tech", "safety", "made"] }, "description": "Kinds of work. `made` are courses the model wrote for the user." },
            "mine": { "type": "boolean", "description": "Only the courses the user took in." },
            "status": { "type": "string", "enum": ["none", "doing", "done", "failed"] },
            "favorite": { "type": "boolean" },
            "sort": { "type": "string", "enum": ["date", "name"] }
        }), &[]) }),
        json!({ "name": UNIT, "description": "One unit of a course: its text, or the task with the draft, what was handed in and its grades, or the test with the open question or the result, and the talk with the helper. Right answers are left out.", "annotations": read,
            "inputSchema": schema(json!({ "course": fields["course"], "unit": fields["unit"] }), &["course", "unit"]) }),
        json!({ "name": SESSIONS, "description": "Past and open practices, the newest first, 20 at a time. With `id`, one of them: the situation, what was said, the open question or scene, and the result. `busy` says that the model is still working: look again after a few seconds.", "annotations": read,
            "inputSchema": schema(json!({ "id": { "type": "integer" }, "kind": { "type": "string", "enum": ["try", "role", "drill", "story", "learn"] }, "offset": { "type": "integer", "minimum": 0 } }), &[]) }),
        edit,
    ]
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// Takes names out of an answer wherever they are.
fn without(v: &mut Value, names: &[&str]) {
    match v {
        Value::Object(m) => {
            m.retain(|k, _| !names.contains(&k.as_str()));
            m.values_mut().for_each(|v| without(v, names));
        }
        Value::Array(a) => a.iter_mut().for_each(|v| without(v, names)),
        _ => {}
    }
}

// ---------- reading ----------
fn courses(x: &Cx, a: &Value) -> Rpc {
    let words = s(a, "text");
    let cats: Vec<&str> = a["cats"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut found = vec![];
    for key in learn::keys(x)? {
        let c = learn::info(x, &key)?;
        let fits = c.fits(x, &words)
            && (cats.is_empty() || cats.contains(&c.cat.as_str()))
            && (a["mine"] != true || c.enrolled_at.is_some())
            && (a["favorite"] != true || c.fav)
            && a["status"].as_str().is_none_or(|s| s == c.status);
        if fits {
            found.push(c);
        }
    }
    if a["sort"] == "name" {
        found.sort_by_key(|c| c.title.to_lowercase());
    } else {
        found.sort_by_key(|c| std::cmp::Reverse(c.at));
    }
    let rows: Vec<Value> = found
        .iter()
        .map(|c| {
            let mut v = c.json(x);
            without(&mut v, &["find", "person", "art", "shape", "groups", "busy", "need", "group"]);
            v
        })
        .collect();
    done(format!("{} courses.", rows.len()), json!({ "courses": rows }))
}

fn unit(x: &Cx, a: &Value) -> Rpc {
    let mut v = learn::unit(x, a)?;
    let title = s(&v["course"], "title");
    v["course"] = json!({ "key": v["course"]["key"], "title": title, "status": v["course"]["status"], "progress": v["course"]["progress"] });
    // The reason of a step teaches; the one of a question gives its answer away.
    if v["kind"] != "steps" {
        without(&mut v, &["answer", "why"]);
    }
    let mut talk = helper::view(x, a)?;
    without(&mut talk, &["answer", "why", "rev", "slow"]);
    v["helper"] = talk;
    without(&mut v, &["art", "slow"]);
    done(format!("{title}: {}", s(a, "unit")), v)
}

fn sessions(x: &Cx, a: &Value) -> Rpc {
    if a["id"].is_null() {
        let v = practice::list(x, a)?;
        return done(format!("{} practices.", v["total"]), v);
    }
    let mut v = practice::view(x, a)?;
    without(&mut v, &["answer", "why", "blocks", "art", "show_art", "slow"]);
    done(format!("{} ({})", s(&v, "title"), s(&v, "state")), v)
}

// ---------- changes ----------
type Work = Box<dyn FnOnce(&Cx) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn whole(a: &Value, k: &str) -> i64 {
    a[k].as_i64().unwrap_or(0)
}

fn own_grade(x: &Cx, a: &Value) -> Out<task::Sub> {
    task::get(x, whole(a, "submission"))
}

/// What an action that needs a card would do now. The card is in `lang`, the language the person reads.
fn plan(x: &Cx, act: &Act, a: &Value, lang: &str) -> Out<Plan> {
    let say = |key: &str, vars: &[(&str, String)]| x.env.texts.t(lang, key, vars);
    let args = a.clone();
    Ok(match act.name {
        "delete_course" => {
            let key = s(a, "course");
            let info = learn::info(x, &key)?;
            if !info.made {
                return Err(tell("Only courses the model made can be removed. Use `leave` for this one."));
            }
            let of = |table: &str| count(x.c, &format!("SELECT count(*) FROM {table} WHERE course = ?1"), [&key]);
            let (subs, talks) = (of("subs")?, of("sessions")?);
            let rows = vec![(say("card.name", &[]), info.title.clone()), (say("card.subs", &[]), subs.to_string()), (say("card.talks", &[]), talks.to_string())];
            let stamp = stamp(&(&key, &info.title, subs, talks));
            Plan { title: say("card.delete_course", &[]), rows, stamp, work: Box::new(move |x| made::delete(x, &args).and_then(|_| done("Course removed.", json!({ "removed": key })))) }
        }
        "delete_practice" => {
            let mut ids: Vec<i64> = a["sessions"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            ids.sort_unstable();
            ids.dedup();
            if ids.is_empty() || ids.len() > MOST {
                return Err(tell(format!("`sessions` must hold 1 to {MOST} ids")));
            }
            let found = ids.iter().map(|id| practice::told(x, *id)?.ok_or_else(|| tell(format!("No practice {id}. Nothing was removed.")))).collect::<Out<Vec<_>>>()?;
            let mut names: Vec<String> = found.iter().take(NAMED).map(|f| f.0.clone()).collect();
            if found.len() > NAMED {
                names.push(say("card.more", &[("n", (found.len() - NAMED).to_string())]));
            }
            let rows = vec![(say("card.count", &[]), found.len().to_string()), (say("card.name", &[]), names.join("\n"))];
            Plan { title: say("card.delete_practice", &[]), rows, stamp: stamp(&found), work: Box::new(move |x| practice::delete(x, &json!({ "ids": ids })).and_then(|v| done(format!("{} practices removed.", v["n"]), v))) }
        }
        "clear_sample" => {
            let n = sample::count(x)?;
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            Plan { title: say("card.clear_sample", &[]), rows: vec![(say("card.count", &[]), n.to_string())], stamp: stamp(&n), work: Box::new(|x| sample::clear(x, &Value::Null).and_then(|v| done("Sample removed.", v))) }
        }
        _ => {
            let sub = own_grade(x, a)?;
            if sub.by.as_deref() != Some("me") {
                return Err(tell("The user did not give this grade. Use `grade_task` or `regrade_task`."));
            }
            let shown = |score: Option<i64>, pass: bool| {
                let verdict = say(if pass { "task.pass" } else { "task.fail" }, &[]);
                format!("{} · {verdict}", score.map_or_else(|| say("task.no_score", &[]), |n| n.to_string()))
            };
            let then = a["pass"].as_bool().map(|pass| shown(a["score"].as_i64().or(pass.then_some(100)), pass)).unwrap_or_else(|| say("card.by_ai", &[]));
            let name = task::of(x, &sub.course, &sub.unit)?.map(|t| t.title).unwrap_or_default();
            let rows = vec![(say("card.name", &[]), name), (say("card.now", &[]), shown(sub.score, sub.pass == Some(true))), (say("card.then", &[]), then)];
            Plan { title: say("card.regrade", &[]), rows, stamp: stamp(&(sub.id, sub.score, sub.pass, &sub.comment)), work: Box::new(move |x| give_grade(x, &args)) }
        }
    })
}

fn give_grade(x: &Cx, a: &Value) -> Rpc {
    let id = &a["submission"];
    if a["pass"].is_boolean() {
        task::grade(x, &json!({ "id": id, "score": a["score"], "pass": a["pass"], "comment": a["comment"] }))?;
        return done("Grade kept.", json!({ "submission": id }));
    }
    task::regrade(x, &json!({ "id": id }))?;
    done("The model is grading it. Look with ai_practice_unit in a few seconds.", json!({ "submission": id }))
}

/// The open question of a test, or its result.
fn test_now(x: &Cx, a: &Value) -> Rpc {
    let v = test::view(x, &s(a, "course"), &s(a, "unit"))?;
    let run = &v["run"];
    let mut out = if run.is_null() { json!({ "result": v["result"] }) } else { json!({ "test": run["id"], "number": run["n"].as_u64().unwrap_or(0) + 1, "total": run["total"], "question": run["questions"].as_array().and_then(|q| q.last()) }) };
    without(&mut out, &["answer", "why"]);
    Ok(out)
}

fn started(session: &Value) -> Rpc {
    done("Started. Look with ai_practice_sessions.", json!({ "session": session }))
}

fn start_practice(x: &Cx, a: &Value) -> Rpc {
    if !a["kind"].is_null() {
        if !x.app.host.can_ask() {
            return Err(tell(NO_MODEL));
        }
        return started(&practice::start(x, a)?["id"]);
    }
    let id = if a["session"].is_null() { practice::try_start(x, a)?["id"].clone() } else { a["session"].clone() };
    let mut talk = a.clone();
    talk["id"] = id.clone();
    if ["title", "goals", "scene", "me", "ai", "prompt"].iter().any(|k| !a[*k].is_null()) && practice::edit(x, &talk)?["started"] == true {
        return Err(tell("This talk has begun already, so its situation cannot change."));
    }
    practice::begin(x, &talk)?;
    started(&id)
}

/// Actions without a card.
fn run_act(x: &Cx, name: &str, a: &Value) -> Rpc {
    let session = json!({ "id": a["session"], "text": a["text"] });
    match name {
        "enroll" => learn::enroll(x, a).and_then(|v| done("Course taken in.", v)),
        "leave" => learn::leave(x, a).and_then(|v| done("Course taken out. What was done in it stays.", v)),
        "favorite" => {
            if learn::info(x, &s(a, "course"))?.enrolled_at.is_none() {
                return Err(tell("Only the user's own courses can be favorites. Use `enroll` first."));
            }
            learn::fav(x, a).and_then(|v| done("Saved.", v))
        }
        "set_order" => learn::seq(x, a).and_then(|v| done("Saved.", v)),
        "complete_unit" => {
            if !a["option"].is_null() && learn::check(x, a)?["ok"] != true {
                return done("That is not the right answer. The user can try again.", json!({ "finished": false, "right": false }));
            }
            match learn::done(x, a) {
                Err(e) if e.1 == "error.locked" => Err(tell("This unit is not finished: an earlier unit comes first, or the question at its end needs a right answer in `option`.")),
                other => other.and_then(|v| done("Unit finished.", v)),
            }
        }
        "save_draft" => {
            let v = task::save_draft(x, a)?;
            if v["clash"] == true { done("Nothing was saved: there is another draft. Ask the user, then send its `rev` to write over it.", v) } else { done("Draft saved.", v) }
        }
        "submit_task" => {
            let mut sent = a.clone();
            sent["kind"] = json!(if a["session"].is_null() { "text" } else { "chat" });
            let v = task::send(x, &sent)?;
            let sub = task::get(x, whole(&v, "id"))?;
            let said = if sub.state == "done" { "Handed in, with the result of the talk." } else if x.app.host.can_ask() { "Handed in. The model is grading it: look with ai_practice_unit in a few seconds." } else { "Handed in. It is graded when the user asks for it in the app." };
            done(said, json!({ "submission": sub.id, "score": sub.score, "pass": sub.pass }))
        }
        "grade_task" | "regrade_task" => {
            if own_grade(x, a)?.by.as_deref() == Some("me") {
                return Err(tell("The user gave this grade. Changing it needs `replace_grade` and its card."));
            }
            give_grade(x, a)
        }
        "set_task_time" => task::set_time(x, a).and_then(|v| done("Time saved.", v)),
        "start_task" => task::start(x, a).and_then(|v| done("The clock is running.", v)),
        "start_test" => test::start(x, a).and_then(|_| done("Ask the user this question.", test_now(x, a)?)),
        "answer_test" => {
            let now = test_now(x, a)?;
            if now["test"].is_null() {
                return Err(tell("No test is open. Use `start_test`."));
            }
            let sent = json!({ "course": a["course"], "unit": a["unit"], "id": now["test"], "n": whole(&now, "number") - 1, "answer": a["answer"] });
            let over = test::answer(x, &sent)?["done"] == true;
            done(if over { "That was the last question." } else { "Answer kept. Here is the next question." }, test_now(x, a)?)
        }
        "start_practice" => start_practice(x, a),
        "say" => practice::say(x, &session).and_then(|_| started(&a["session"])),
        "answer_question" => {
            if a["option"].is_null() {
                return practice::next_question(x, &session).and_then(|_| started(&a["session"]));
            }
            let open = practice::view(x, &session)?["drill"]["question"].clone();
            if open.is_null() || !open["picked"].is_null() {
                return Err(tell("No question is open. Call this without `option` to go on to the next one."));
            }
            let v = practice::pick_answer(x, &json!({ "id": a["session"], "question": open["id"], "option": a["option"] }))?;
            done(if v["ok"] == true { "Right." } else { "Not right. The reason is on the screen." }, v)
        }
        "choose" => {
            let story = practice::view(x, &session)?["story"].clone();
            let option = s(a, "option").parse::<i64>().unwrap_or(0) - 1;
            practice::pick_turn(x, &json!({ "id": a["session"], "n": story["n"], "option": option })).and_then(|_| started(&a["session"]))
        }
        "end_practice" => practice::end(x, &session).and_then(|v| done("Ended.", v)),
        "restart_practice" => {
            let v = practice::again(x, &session)?;
            practice::begin(x, &v)?;
            started(&v["id"])
        }
        "make_course" => {
            let mut wish = a.clone();
            let source = s(a, "source");
            wish["file"] = if source.is_empty() { Value::Null } else { json!(files::from_text(x, &source)?) };
            if s(a, "topic").is_empty() {
                return Err(user("error.nothing"));
            }
            made::start(x, &wish).and_then(|v| done("The course is being written, which takes a minute or two. Look with ai_practice_unit.", json!({ "course": v["key"], "unit": "ch1" })))
        }
        "retry_chapter" => made::retry(x, &json!({ "course": a["course"], "what": a["part"] })).and_then(|v| done("It is being written.", v)),
        "answer_quiz" => made::pick(x, a).and_then(|v| done(if v["ok"] == true { "Right." } else { "Not right." }, v)),
        "ask_helper" => helper::ask(x, &json!({ "course": a["course"], "unit": a["unit"], "kind": "free", "text": a["text"] })).and_then(|v| done("The helper is answering. Look with ai_practice_unit in a few seconds.", v)),
        _ => {
            let added = sample::load(x, a)?;
            done(if added["added"] == true { "Sample records added. They are made up." } else { "The sample is there already." }, added)
        }
    }
}

const NO_MODEL: &str = "This needs the app's model, which answers only while the plugin is used inside the app";

fn find(a: &Value) -> Out<&'static Act> {
    let name = a["action"].as_str().unwrap_or_default();
    ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))
}

fn edit(app: &Arc<App>, a: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let act = find(a)?;
    if let Some(k) = act.needs.iter().find(|k| a[**k].is_null()) {
        return Err(tell(format!("`{}` needs `{k}`", act.name)));
    }
    if act.model && outside {
        return Err(tell(NO_MODEL));
    }
    if !act.asks {
        return app.write(|x| run_act(x, act.name, a));
    }
    if outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    app.write(|x| {
        let plan = plan(x, act, a, &x.env.lang)?;
        if given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        (plan.work)(x)
    })
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if !outside {
        app.tidy()?;
    }
    let out = match name {
        COURSES => app.read(|x| courses(x, args)),
        UNIT => app.read(|x| unit(x, args)),
        SESSIONS => app.read(|x| sessions(x, args)),
        EDIT => edit(app, args, stamp, outside),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    out.map_err(|e| in_english(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &Arc<App>, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let plan = find(args).and_then(|act| if act.asks { app.read(|x| plan(x, act, args, lang)) } else { Err(tell(format!("`{}` needs no card", act.name))) });
    let plan = plan.map_err(|e| in_english(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
