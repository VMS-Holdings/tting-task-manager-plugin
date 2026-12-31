//! What the actions of the tools do, and what a card tells of the ones that cannot be taken back. The card and the work are one
//! plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::Cx;
use crate::db::count;
use crate::rpc::{Out, Rpc, s, user};
use crate::tools::{EDIT_COURSE, EDIT_HELPER, EDIT_SESSION, EDIT_SETTINGS, EDIT_TASK, EDIT_TEST, HELPER, SAMPLE, SESSIONS, TASKS, TESTS, UNIT, done, tell};
use crate::{files, helper, learn, made, practice, sample, settings, task, test};
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Practices removed at once.
pub const MOST: usize = 50;
/// Titles named on a card.
const NAMED: usize = 5;
/// What can be changed of a talk before it begins.
pub const SITUATION: [&str; 6] = ["title", "goals", "scene", "me", "ai", "prompt"];

type Work = Box<dyn FnOnce(&Cx) -> Rpc>;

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

fn whole(a: &Value, k: &str) -> i64 {
    a[k].as_i64().unwrap_or(0)
}

fn any(a: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|k| !a[*k].is_null())
}

/// The same with the names the methods of the screen know.
fn session(a: &Value) -> Value {
    let mut v = a.clone();
    v["id"] = a["session"].clone();
    v
}

fn made_course(x: &Cx, a: &Value) -> Out<learn::Info> {
    let info = learn::info(x, &s(a, "course"))?;
    if info.made { Ok(info) } else { Err(tell("This course came with the plugin. That works only for courses the model wrote.")) }
}

/// What an action that needs a card would do now. The card is in `lang`, the language the person reads.
pub fn plan(x: &Cx, act: (&str, &str), a: &Value, lang: &str) -> Out<Plan> {
    let word = |key: &str, vars: &[(&str, String)]| x.env.texts.t(lang, key, vars);
    let row = |key: &str, value: String| (word(key, &[]), value);
    let args = a.clone();
    let (title, rows, stamp, work): (&str, _, _, Work) = match act {
        (EDIT_COURSE, "delete") => {
            let info = made_course(x, a).map_err(|_| tell("Only courses the model wrote can be removed. Use `leave` for this one."))?;
            let key = info.key;
            let of = |table: &str| count(x.c, &format!("SELECT count(*) FROM {table} WHERE course = ?1"), [&key]);
            let (subs, talks) = (of("subs")?, of("sessions")?);
            let rows = vec![row("card.name", info.title.clone()), row("card.subs", subs.to_string()), row("card.talks", talks.to_string())];
            ("card.delete_course", rows, stamp(&(&key, info.title, subs, talks)), Box::new(move |x| made::delete(x, &args).and_then(|_| done("Course removed.", json!({ "removed": key })))))
        }
        (EDIT_COURSE, "rewrite_part") => {
            let (info, part) = (made_course(x, a)?, s(a, "part"));
            let key = if part.len() == 1 { format!("ch{part}") } else { part.clone() };
            if info.unit(&key)?.state == Some("making") {
                return Err(tell("This part is being written already."));
            }
            let Some((name, kept)) = made::part(x, &info.key, &part)? else { return Err(tell("This part is not there yet. Use `write_missing`.")) };
            let mut rows = vec![row("card.course", info.title), row("card.part", name)];
            if part == "quiz" {
                rows.push(row("card.answered", made::answered(x, &info.key)?.0.to_string()));
            }
            let work = move |x: &Cx| made::retry(x, &json!({ "course": args["course"], "what": part })).and_then(|_| done(format!("It is being written. Look with `{UNIT}`, `{TASKS}` or `{TESTS}` in a minute."), json!({ "course": args["course"], "unit": key })));
            ("card.rewrite", rows, stamp(&kept), Box::new(work))
        }
        (EDIT_TEST, "restart_quiz") => {
            let info = made_course(x, a)?;
            let (answered, total) = made::answered(x, &info.key)?;
            if answered == 0 {
                return Err(tell("No question of it is answered yet."));
            }
            let score = info.unit("quiz")?.score;
            let mut rows = vec![row("card.course", info.title), row("card.answered", format!("{answered}/{total}"))];
            rows.extend(score.map(|n| row("card.now", n.to_string())));
            let kept = made::part(x, &info.key, "quiz")?;
            ("card.restart_quiz", rows, stamp(&kept), Box::new(move |x| made::again(x, &args).and_then(|_| done("The questions can be answered again, in a new order.", json!({ "course": args["course"], "score_before": score })))))
        }
        (EDIT_SESSION, "delete") => {
            let mut ids: Vec<i64> = a["sessions"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            ids.sort_unstable();
            ids.dedup();
            let found = ids.iter().map(|id| practice::told(x, *id)?.ok_or_else(|| tell(format!("No practice {id}. Nothing was removed.")))).collect::<Out<Vec<_>>>()?;
            let mut names: Vec<String> = found.iter().take(NAMED).map(|f| f.0.clone()).collect();
            if found.len() > NAMED {
                names.push(word("card.more", &[("n", (found.len() - NAMED).to_string())]));
            }
            let rows = vec![row("card.count", found.len().to_string()), row("card.name", names.join("\n"))];
            ("card.delete_practice", rows, stamp(&found), Box::new(move |x| practice::delete(x, &json!({ "ids": ids })).and_then(|v| done(format!("{} practices removed.", v["n"]), v))))
        }
        (EDIT_HELPER, "clear") => {
            let (info, unit) = learn::here(x, a)?;
            let said = helper::view(x, a)?["msgs"].take();
            let n = said.as_array().map_or(0, Vec::len);
            if n == 0 {
                return Err(tell("Nothing was said to the helper of this unit."));
            }
            let rows = vec![row("card.course", info.title.clone()), row("card.part", info.unit(&unit)?.title.clone()), row("card.count", n.to_string())];
            ("card.clear_helper", rows, stamp(&said.to_string()), Box::new(move |x| helper::clear(x, &args).and_then(|_| done("The talk with the helper was removed.", json!({ "removed": n })))))
        }
        (SAMPLE, _) => {
            let n = sample::count(x)?;
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            ("card.clear_sample", vec![row("card.count", n.to_string())], stamp(&n), Box::new(|x| sample::clear(x, &Value::Null).and_then(|v| done("Sample removed.", v))))
        }
        _ => {
            let sub = task::get(x, whole(a, "submission"))?;
            if sub.by.as_deref() != Some("me") {
                return Err(tell("The user did not give this grade. Use `grade` or `regrade`."));
            }
            if a["pass"].is_null() && any(a, &["score", "comment"]) {
                return Err(tell("`score` and `comment` need `pass`. Without all three the model grades anew."));
            }
            let shown = |score: Option<i64>, pass: bool| {
                let verdict = word(if pass { "task.pass" } else { "task.fail" }, &[]);
                format!("{} · {verdict}", score.map_or_else(|| word("task.no_score", &[]), |n| n.to_string()))
            };
            let then = a["pass"].as_bool().map(|pass| shown(a["score"].as_i64().or(pass.then_some(100)), pass)).unwrap_or_else(|| word("card.by_ai", &[]));
            let name = task::of(x, &sub.course, &sub.unit)?.map(|t| t.title).unwrap_or_default();
            let rows = vec![row("card.name", name), row("card.now", shown(sub.score, sub.pass == Some(true))), row("card.then", then)];
            ("card.regrade", rows, stamp(&(sub.id, sub.score, sub.pass, &sub.comment)), Box::new(move |x| give_grade(x, &args)))
        }
    };
    Ok(Plan { title: word(title, &[]), rows, stamp, work })
}

pub fn run(x: &Cx, act: (&str, &str), a: &Value) -> Rpc {
    match act.0 {
        EDIT_COURSE => course(x, act.1, a),
        EDIT_TASK => in_task(x, act.1, a),
        EDIT_TEST => in_test(x, act.1, a),
        EDIT_SESSION => in_session(x, act.1, a),
        EDIT_HELPER => with_helper(x, act.1, a),
        EDIT_SETTINGS if !any(a, &["way", "prefs"]) => Err(tell("Give `way`, `prefs` or both. Nothing was changed.")),
        EDIT_SETTINGS => settings::set_writing(x, a).and_then(|v| done("Saved for the next course.", v)),
        _ => {
            let added = sample::load(x, a)?;
            done(if added["added"] == true { "Sample records added. They are made up." } else { "The sample is there already." }, added)
        }
    }
}

fn course(x: &Cx, act: &str, a: &Value) -> Rpc {
    if act == "make" {
        return make(x, a);
    }
    let info = learn::info(x, &s(a, "course"))?;
    let mine = info.enrolled_at.is_some();
    match act {
        "enroll" => learn::enroll(x, a).and_then(|v| done("Course taken in.", v)),
        "leave" | "favorite" if !mine => Err(tell("This is not one of the user's own courses. `enroll` puts it there.")),
        "leave" => learn::leave(x, a).and_then(|v| done("Course taken out. What was done in it stays.", v)),
        "favorite" => learn::fav(x, a).and_then(|v| done("Saved.", v)),
        "set_order" if info.made => Err(tell("The parts of a course the model wrote have no order to keep.")),
        "set_order" => learn::seq(x, a).and_then(|v| done("Saved.", v)),
        "write_missing" => {
            let info = made_course(x, a)?;
            if !info.units.iter().any(|u| u.state == Some("failed")) {
                return Err(tell("Nothing is missing, or it is being written now."));
            }
            made::retry(x, &json!({ "course": info.key, "what": "all" })).and_then(|v| done("What is missing is being written.", v))
        }
        _ => complete(x, a),
    }
}

fn complete(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = learn::here(x, a)?;
    if info.unit(&unit)?.kind == "chapter" {
        if !a["option"].is_null() {
            return Err(tell("A chapter has no question at its end: leave `option` out."));
        }
        let n = unit.trim_start_matches("ch").parse::<u64>().unwrap_or(0);
        return made::read(x, &json!({ "course": info.key, "n": n })).and_then(|v| done("Chapter finished.", v));
    }
    if !a["option"].is_null() && learn::check(x, a)?["ok"] != true {
        return done("That is not the right answer. The user can try again.", json!({ "finished": false, "right": false }));
    }
    match learn::done(x, a) {
        Err(e) if e.1 == "error.locked" => Err(tell("This unit is not finished: an earlier unit comes first, or the question at its end needs a right answer in `option`.")),
        Err(e) if e.1 == "error.bad_value" => Err(tell("Only units to read or to follow are finished this way. A task ends with its grade, a test with its last answer.")),
        other => other.and_then(|v| done("Unit finished.", v)),
    }
}

fn make(x: &Cx, a: &Value) -> Rpc {
    let mut wish = a.clone();
    let source = s(a, "source");
    if s(a, "topic").is_empty() {
        return Err(user("error.nothing"));
    }
    if !a["prefs"].is_null() && a["way"] != "custom" {
        return Err(tell("`prefs` count only with `way` custom."));
    }
    if a["way"].is_null() {
        wish["way"] = settings::writing(x)?["way"].take();
    }
    if wish["way"] == "custom" {
        wish["prefs"] = settings::mixed(x, &a["prefs"])?;
    }
    wish["file"] = if source.is_empty() { Value::Null } else { json!(files::from_text(x, &source)?) };
    made::start(x, &wish).and_then(|v| done(format!("The course is being written, which takes a minute or two. Look with `{UNIT}`."), json!({ "course": v["key"], "unit": "ch1", "way": wish["way"] })))
}

fn grade_of(sub: &task::Sub) -> Value {
    json!({ "score": sub.score, "pass": sub.pass, "comment": sub.comment, "by": sub.by })
}

fn give_grade(x: &Cx, a: &Value) -> Rpc {
    let id = &a["submission"];
    let was = grade_of(&task::get(x, whole(a, "submission"))?);
    if a["pass"].is_boolean() {
        task::grade(x, &json!({ "id": id, "score": a["score"], "pass": a["pass"], "comment": a["comment"] }))?;
        return done("Grade kept.", json!({ "submission": id, "was": was }));
    }
    task::regrade(x, &json!({ "id": id }))?;
    done(format!("The model is grading it. Look with `{TASKS}` in a few seconds."), json!({ "submission": id, "was": was }))
}

fn in_task(x: &Cx, act: &str, a: &Value) -> Rpc {
    match act {
        "save_draft" => {
            let (info, unit) = learn::here(x, a)?;
            if info.unit(&unit)?.kind != "task" {
                return Err(tell("This unit is no task."));
            }
            let (before, _) = task::draft(x, &info.key, &unit)?;
            let mut sent = a.clone();
            sent["force"] = json!(before.trim().is_empty());
            let mut v = task::save_draft(x, &sent)?;
            if v["clash"] == true {
                return done("Nothing was saved: there is another draft. Ask the user, then send its `rev` to write over it.", v);
            }
            v["before"] = json!(before);
            done("Draft saved.", v)
        }
        "submit" => {
            if a["text"].is_null() == a["session"].is_null() {
                return Err(tell("Give either `text` or `session`. Nothing was handed in."));
            }
            let mut sent = a.clone();
            sent["kind"] = json!(if a["session"].is_null() { "text" } else { "chat" });
            let v = task::send(x, &sent)?;
            let sub = task::get(x, whole(&v, "id"))?;
            let said = if sub.state == "done" {
                "Handed in, with the result of the talk.".into()
            } else if x.app.host.can_ask() {
                format!("Handed in. The model is grading it: look with `{TASKS}` in a few seconds.")
            } else {
                "Handed in. It is graded when the user asks for it in the app.".into()
            };
            done(said, json!({ "submission": sub.id, "score": sub.score, "pass": sub.pass }))
        }
        "set_time" => {
            let (info, unit) = learn::here(x, a)?;
            let was = task::time_of(x, &info.key, &unit)?;
            if a["due"].is_null() && !a["due_time"].is_null() {
                return Err(tell("`due_time` needs `due`. Nothing was changed."));
            }
            task::set_time(x, a)?;
            learn::join(x, &info.key)?;
            done("Time saved.", json!({ "time": task::time_of(x, &info.key, &unit)?, "was": was }))
        }
        "start_clock" => {
            let (info, unit) = learn::here(x, a)?;
            if task::time_of(x, &info.key, &unit)?["limit"].is_null() {
                return Err(tell("This task has no time limit. `set_time` gives it one."));
            }
            task::start(x, a)?;
            done("The clock is running.", json!({ "time": task::time_of(x, &info.key, &unit)? }))
        }
        _ => {
            let sub = task::get(x, whole(a, "submission"))?;
            if sub.by.as_deref() == Some("me") {
                return Err(tell("The user gave this grade. Changing it needs `replace_grade` and its card."));
            }
            if act != "grade_by_goals" {
                return give_grade(x, a);
            }
            if sub.state == "done" {
                return Err(tell("It has a grade already. `grade` puts the user's own in its place."));
            }
            goals_fit(task::of(x, &sub.course, &sub.unit)?.map_or(0, |t| t.goals.len()), a)?;
            task::grade_self(x, &json!({ "id": sub.id, "goals": a["marks"] }))?;
            done("Grade kept.", grade_of(&task::get(x, sub.id)?))
        }
    }
}

fn goals_fit(goals: usize, a: &Value) -> Out<()> {
    let given = a["marks"].as_array().map_or(0, Vec::len);
    if given == goals { Ok(()) } else { Err(tell(format!("`marks` needs one for each of the {goals} goals, in their order."))) }
}

/// The open question of a test, or its result.
fn test_now(x: &Cx, course: &Value) -> Rpc {
    let v = test::view(x, course.as_str().unwrap_or_default(), "test")?;
    let run = &v["run"];
    if !run.is_null() {
        return Ok(json!({ "test": run["id"], "number": run["n"].as_u64().unwrap_or(0) + 1, "total": run["total"], "question": run["questions"].as_array().and_then(|q| q.last()) }));
    }
    let r = &v["result"];
    Ok(json!({ "result": { "score": r["score"], "pass": r["pass"], "best": r["best"] } }))
}

fn in_test(x: &Cx, act: &str, a: &Value) -> Rpc {
    let info = learn::info(x, &s(a, "course"))?;
    if act == "answer_quiz" {
        if !info.made {
            return Err(tell("The test of this course takes `start` and `answer`."));
        }
        if info.unit("quiz")?.state != Some("ready") {
            return Err(tell("The questions of this course are not written yet."));
        }
        return made::pick(x, a).and_then(|v| done(if v["ok"] == true { "Right." } else { "Not right." }, v));
    }
    if info.made {
        return Err(tell(format!("A course the model wrote has questions instead: read them with `{TESTS}` and use `answer_quiz`.")));
    }
    let mut here = json!({ "course": info.key, "unit": "test" });
    if act == "start" {
        test::start(x, &here)?;
        return done("Ask the user this question.", test_now(x, &a["course"])?);
    }
    let now = test_now(x, &a["course"])?;
    if now["test"].is_null() {
        return Err(tell("No test is open. Use `start`."));
    }
    (here["id"], here["n"], here["answer"]) = (now["test"].clone(), json!(whole(&now, "number") - 1), a["answer"].clone());
    let over = match test::answer(x, &here) {
        Err(e) if e.1 == "error.bad_value" => return Err(tell("The answer does not have the shape this question asks for, or names an id it does not have. Nothing was kept.")),
        other => other?["done"] == true,
    };
    done(if over { "That was the last question." } else { "Answer kept. Here is the next question." }, test_now(x, &a["course"])?)
}

fn started(session: &Value) -> Rpc {
    done(format!("Started. Look with `{SESSIONS}`."), json!({ "session": session }))
}

fn change(x: &Cx, a: &Value) -> Out<()> {
    if practice::edit(x, &session(a))?["started"] == true { Err(tell("This talk has begun already, so its situation cannot change. `restart` begins a new one with the changes.")) } else { Ok(()) }
}

fn in_session(x: &Cx, act: &str, a: &Value) -> Rpc {
    let one = session(a);
    match act {
        "start" => practice::start(x, a).and_then(|v| started(&v["id"])),
        "start_task" => {
            let id = practice::try_start(x, a)?["id"].clone();
            let mut talk = a.clone();
            talk["session"] = id.clone();
            if any(a, &SITUATION) {
                change(x, &talk)?;
            }
            practice::begin(x, &session(&talk))?;
            started(&id)
        }
        "begin" => {
            if any(a, &SITUATION) {
                change(x, a)?;
            }
            practice::begin(x, &one)?;
            started(&a["session"])
        }
        "change" => {
            if !any(a, &SITUATION) {
                return Err(tell(format!("Give at least one of: {}.", SITUATION.join(", "))));
            }
            change(x, a)?;
            done("Changed. `begin` starts the talk.", json!({ "session": a["session"] }))
        }
        "say" => practice::say(x, &one).and_then(|_| started(&a["session"])),
        "answer_question" => {
            let open = practice::view(x, &one)?["drill"]["question"].clone();
            if open.is_null() || !open["picked"].is_null() {
                return Err(tell("No question is open. `next_question` goes on to the next one."));
            }
            let v = practice::pick_answer(x, &json!({ "id": a["session"], "question": open["id"], "option": a["option"] }))?;
            done(if v["ok"] == true { "Right." } else { "Not right. The reason is on the screen." }, v)
        }
        "next_question" => {
            let drill = practice::view(x, &one)?["drill"].clone();
            if drill.is_null() {
                return Err(tell("Only a practice of the kind drill has questions."));
            }
            if drill["question"]["id"].is_i64() && drill["question"]["picked"].is_null() {
                return Err(tell("The open question is not answered yet."));
            }
            practice::next_question(x, &one).and_then(|_| started(&a["session"]))
        }
        "choose" => {
            let story = practice::view(x, &one)?["story"].clone();
            let scene = story["scenes"].as_array().and_then(|l| l.last()).filter(|l| l["picked"].is_null());
            if scene.is_none() || a["option"] == "4" {
                return Err(tell("No scene waits for a choice, or `option` is not 1, 2 or 3."));
            }
            let option = s(a, "option").parse::<i64>().unwrap_or(0) - 1;
            practice::pick_turn(x, &json!({ "id": a["session"], "n": story["n"], "option": option })).and_then(|_| started(&a["session"]))
        }
        "end" => practice::end(x, &one).and_then(|v| match v["state"].as_str() {
            Some("scoring") => done(format!("Ended. The result is being made: look with `{SESSIONS}`."), v),
            Some("closed") => done("Ended. Nothing was said or chosen in it, so there is no result and it is not kept in the list.", v),
            Some("live") => done("Questions have no end. They wait where they are.", v),
            _ => done("It had ended already.", v),
        }),
        "retry" => {
            if practice::view(x, &one)?["error"].is_null() {
                return Err(tell("Nothing failed in this practice."));
            }
            practice::retry(x, &one).and_then(|_| started(&a["session"]))
        }
        "stop" => {
            if practice::view(x, &one)?["busy"].is_null() {
                return Err(tell("The model is not working on this practice."));
            }
            practice::stop(x, &one).and_then(|v| done("Stopped. `retry` asks the model again.", v))
        }
        "grade_by_goals" => {
            let v = practice::view(x, &one)?;
            if v["state"] != "scoring" {
                return Err(tell("Only an ended talk without a result can be graded by the user."));
            }
            goals_fit(v["goals"].as_array().map_or(0, Vec::len), a)?;
            practice::grade_self(x, &json!({ "id": a["session"], "goals": a["marks"] }))?;
            done("Grade kept.", json!({ "session": a["session"], "score": practice::view(x, &one)?["result"]["score"] }))
        }
        _ => {
            let old = practice::view(x, &one)?;
            if matches!(old["state"].as_str(), Some("making" | "failed")) {
                return Err(tell("This practice was never there to begin with. `retry` has the model make it again."));
            }
            if any(a, &SITUATION) && !matches!(old["kind"].as_str(), Some("try" | "role")) {
                return Err(tell("Only a talk has a situation to change. Leave the changes out."));
            }
            let v = if any(a, &SITUATION) { practice::copy(x, &one)? } else { practice::again(x, &one)? };
            if v["id"].is_i64() && practice::view(x, &v)?["state"] == "ready" {
                practice::begin(x, &v)?;
            }
            started(&v["id"])
        }
    }
}

fn with_helper(x: &Cx, act: &str, a: &Value) -> Rpc {
    match act {
        "ask" => {
            let kind = a["kind"].as_str().unwrap_or("free");
            if (kind == "free") == a["text"].is_null() {
                return Err(tell("`text` goes with `kind` free, and only with it."));
            }
            if helper::view(x, a)?["ok"] != true {
                return Err(tell("The helper has nothing to help with in this unit."));
            }
            helper::ask(x, &json!({ "course": a["course"], "unit": a["unit"], "kind": kind, "text": a["text"] })).and_then(|v| done(format!("The helper is answering. Look with `{HELPER}` in a few seconds."), v))
        }
        "answer" => {
            helper::answer(x, a)?;
            let ok = helper::view(x, a)?["msgs"][whole(a, "n") as usize]["q"]["ok"] == true;
            done(if ok { "Right." } else { "Not right. The user can try again." }, json!({ "ok": ok }))
        }
        _ => {
            if helper::view(x, a)?["busy"] != true {
                return Err(tell("The helper is not answering now."));
            }
            helper::stop(x, a).and_then(|v| done("Stopped.", v))
        }
    }
}
