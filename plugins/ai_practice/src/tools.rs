//! What an assistant can do here: the same data and actions as the screen, with a pair of tools for each kind of thing the person
//! keeps. What cannot be taken back shows a card first.
use crate::acts::{self, MOST};
use crate::answers;
use crate::app::App;
use crate::fits::fits;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const COURSES: &str = "ai_practice_courses";
pub const UNIT: &str = "ai_practice_unit";
pub const TASKS: &str = "ai_practice_tasks";
pub const TESTS: &str = "ai_practice_tests";
pub const SESSIONS: &str = "ai_practice_sessions";
pub const HELPER: &str = "ai_practice_helper";
pub const TOPICS: &str = "ai_practice_topics";
pub const SETTINGS: &str = "ai_practice_settings";
pub const EDIT_COURSE: &str = "ai_practice_edit_course";
pub const EDIT_TASK: &str = "ai_practice_edit_task";
pub const EDIT_TEST: &str = "ai_practice_edit_test";
pub const EDIT_SESSION: &str = "ai_practice_edit_session";
pub const EDIT_HELPER: &str = "ai_practice_edit_helper";
pub const EDIT_SETTINGS: &str = "ai_practice_edit_settings";
pub const SAMPLE: &str = "ai_practice_sample";

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// The model of the app has to answer, so it works only inside the app.
    inside: bool,
    /// A person approves it on a card.
    asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, inside: false, asks: false, covers }
}

const fn inside(act: Act) -> Act {
    Act { inside: true, ..act }
}

const fn asks(act: Act) -> Act {
    Act { asks: true, ..act }
}

pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    props: fn() -> Value,
    acts: &'static [Act],
}

struct Look {
    name: &'static str,
    does: &'static str,
    props: fn() -> Value,
    needs: &'static [&'static str],
    covers: &'static [&'static str],
}

static LOOKS: [Look; 8] = [
    Look { name: COURSES, does: "Courses on using AI at work, with how far the user got and the units of each. With `course`, one of them, with the unit that was not passed, the course to take next and, for one the model wrote, what the user had asked for.",
        props: courses_props, needs: &[], covers: &["state", "finish"] },
    Look { name: UNIT, does: "The text of one unit to read or to follow step by step, or a chapter of a course the model wrote. The right answer to its question is left out.",
        props: || json!({ "course": course(), "unit": unit() }), needs: &["course", "unit"], covers: &["unit"] },
    Look { name: TASKS, does: "The tasks of the user's courses, with their time and whether something is written or handed in. With `course` and `unit`, one of them: what it asks for, the draft, the talks about it, and the last seven submissions with their grades.",
        props: || json!({ "course": course(), "unit": unit(), "before": whole(0, "Id of the oldest submission you have. Gives the seven before it."), "submission": whole(1, "Id of one submission, with the words of a file too. Takes nothing else with it.") }), needs: &[], covers: &["tasks", "unit", "task.older"] },
    Look { name: TESTS, does: "The tests of the user's courses and the questions at the end of the courses the model wrote, with their scores. With `course`, its test: the open question or the result. Right answers are left out.",
        props: || json!({ "course": course() }), needs: &[], covers: &["unit"] },
    Look { name: SESSIONS, does: "Past and open practices, the newest first, 20 at a time: `try` is a talk about a task, `role` a role play, `drill` endless questions, `story` a story to choose through, `learn` a course the model wrote. With `session`, one of them: the situation, what was said, the open question or scene, and the result. `busy` says that the model is still working: look again after a few seconds.",
        props: || json!({ "session": session(), "kind": one_of(&["try", "role", "drill", "story", "learn"], "Only this kind."), "offset": whole(0, "How many of them you have already.") }), needs: &[], covers: &["sessions", "session"] },
    Look { name: HELPER, does: "The talk with the helper of a unit. It begins anew after three hours. `n` is the place of a message, needed to answer its question.",
        props: || json!({ "course": course(), "unit": unit() }), needs: &["course", "unit"], covers: &["helper"] },
    Look { name: TOPICS, does: "Topics that come with the plugin for a kind of practice, when the user has none in mind.",
        props: || json!({ "kind": one_of(&["role", "learn", "drill", "story"], "`learn`: a course the model writes.") }), needs: &["kind"], covers: &["topics", "topics.lucky"] },
    Look { name: SETTINGS, does: "How the model writes courses for the user: the way chosen last and, for the way custom, what the user wishes.",
        props: || json!({}), needs: &[], covers: &[] },
];

pub static EDITS: [Edit; 7] = [
    Edit { name: EDIT_COURSE, does: "Changes the user's courses and finishes the units to read. The user is the one learning: never answer for them.", props: course_props, acts: &[
        act("enroll", "Puts a course among the user's own.", &["course"], &[], &["enroll"]),
        act("leave", "Takes a course out of the user's own. What was done in it stays.", &["course"], &[], &["leave"]),
        act("favorite", "Marks one of the user's courses as a favorite, or not.", &["course", "on"], &[], &["fav"]),
        act("set_order", "Whether the units of a course open only one after another (`on`) or in any order.", &["course", "on"], &[], &["seq"]),
        act("complete_unit", "Finishes a unit to read or to follow, or a chapter. When the reading ends with a question, `option` is the user's answer to it.", &["course", "unit"], &["option"], &["unit.done", "check", "made.read"]),
        inside(act("make", "Lets the model write a short course: four chapters, six questions and a task. `source` is text it is written from. Without `way`, the one the user chose last.", &["topic"], &["person", "way", "prefs", "source"], &["made.start"])),
        inside(act("write_missing", "Lets the model write what is missing in a course after it failed.", &["course"], &[], &["made.retry"])),
        inside(asks(act("rewrite_part", "Lets the model write one part of a course again. The one there now is lost.", &["course", "part"], &[], &["made.retry"]))),
        asks(act("delete", "Removes a course the model wrote, with everything done in it.", &["course"], &[], &["made.delete"])),
    ] },
    Edit { name: EDIT_TASK, does: "Changes what the user does in a task: the draft, what is handed in, its grade and the time. Text has to be the user's own words: never write it for them. Files cannot be handed in here: the user picks them on the screen.", props: task_props, acts: &[
        act("save_draft", "Keeps an answer the user is still writing. When there is a draft already, `rev` is its number from `ai_practice_tasks`. Gives the draft before.", &["course", "unit", "text"], &["rev"], &["draft.save"]),
        act("submit", "Hands in a task: either `text`, or `session`, an ended talk of this task. Grading goes on behind.", &["course", "unit"], &["text", "session"], &["task.send"]),
        act("grade", "Gives a submission the user's own grade. Without `score`, passed counts as 100. Gives the grade before.", &["submission", "pass"], &["score", "comment"], &["task.grade"]),
        act("grade_by_goals", "Grades a submission that has no grade yet from what the user says of each goal.", &["submission", "marks"], &[], &["task.self"]),
        inside(act("regrade", "Lets the model grade a submission again. Gives the grade before.", &["submission"], &[], &["task.regrade"])),
        asks(act("replace_grade", "Changes a grade the user gave: to the given `pass` and `score`, or, without `pass`, to a new one of the model.", &["submission"], &["pass", "score", "comment"], &["task.regrade"])),
        act("set_time", "Sets the time of a task. What is left out is taken away: `limit`, `due`, `due_time` and `ends`. Gives the time before.", &["course", "unit"], &["limit", "due", "due_time", "ends"], &["task.time"]),
        act("start_clock", "Starts the clock of a task with a time limit, also after it ran out.", &["course", "unit"], &[], &["task.start"]),
    ] },
    Edit { name: EDIT_TEST, does: "Takes a test with the user. Every answer has to be the user's own. Never tell them the right answer of an open question.", props: test_props, acts: &[
        act("start", "Begins the test of a course, or goes on with the one that is open. Gives the question to answer.", &["course"], &[], &["test.start"]),
        act("answer", "Answers the open question of a test. `answer` is an id (one), a list of ids (many, and order from first to last), an object from left ids to right ids (match), or words (blank, short).", &["course", "answer"], &[], &["test.answer"]),
        act("answer_quiz", "Answers question `n` (from 0) of the questions of a course the model wrote. Only the first answer counts.", &["course", "n", "option"], &[], &["quiz.pick"]),
        asks(act("restart_quiz", "Takes the answers to the questions of a course the model wrote away, to answer them again.", &["course"], &[], &["quiz.again"])),
    ] },
    Edit { name: EDIT_SESSION, does: "Practices with the user: talks, role plays, questions and stories. Every message and choice has to be what the user said or chose. Never say or choose anything for them.", props: session_props, acts: &[
        inside(act("start", "Has the model make a practice about a `topic`: role, drill or story. A role play then waits for `begin`.", &["kind", "topic"], &["person"], &["practice.start"])),
        inside(act("start_task", "Begins a talk about a task, or goes on with the open one. `fresh` begins a new one. The situation can be changed for it.", &["course", "unit"], &["fresh", "title", "goals", "scene", "me", "ai", "prompt"], &["try.start"])),
        act("change", "Changes the situation of a talk that has not begun.", &["session"], &acts::SITUATION, &["session.edit"]),
        inside(act("begin", "Begins a talk that is ready, with changes when some are given.", &["session"], &acts::SITUATION, &["session.begin"])),
        inside(act("say", "Says something in a talk that is going on. The other side answers behind: look with `ai_practice_sessions`.", &["session", "text"], &[], &["session.say"])),
        act("answer_question", "Answers the open question of a drill.", &["session", "option"], &[], &["drill.pick"]),
        inside(act("next_question", "Goes on to the next question of a drill.", &["session"], &[], &["drill.next"])),
        inside(act("choose", "Chooses what to do in the open scene of a story: `option` is 1, 2 or 3.", &["session", "option"], &[], &["story.pick"])),
        act("end", "Ends a talk or a story. The result is made behind.", &["session"], &[], &["session.end"]),
        inside(act("retry", "Asks the model again after it failed (`error` of the practice).", &["session"], &[], &["session.retry"])),
        inside(act("stop", "Stops the model when it takes too long.", &["session"], &[], &["session.stop"])),
        act("grade_by_goals", "Grades an ended talk that got no result, from what the user says of each goal.", &["session", "marks"], &[], &["session.self"]),
        inside(act("restart", "Begins the same situation again as a new practice, for a talk also with changes. The old one stays.", &["session"], &acts::SITUATION, &["session.again", "session.copy"])),
        asks(act("delete", "Removes 1 to 50 past practices.", &["sessions"], &[], &["session.delete"])),
    ] },
    Edit { name: EDIT_HELPER, does: "Talks with the helper of a unit, an AI that explains its text. Answers have to be the user's own.", props: helper_props, acts: &[
        inside(act("ask", "Asks the helper: a question in `text`, or with `kind` for simpler words, a summary or a question to answer.", &["course", "unit"], &["kind", "text"], &["helper.ask"])),
        act("answer", "Answers the question of the helper at the place `n` with the ids in `picked`.", &["course", "unit", "n", "picked"], &[], &["helper.answer"]),
        inside(act("stop", "Stops the helper when it takes too long.", &["course", "unit"], &[], &["helper.stop"])),
        asks(act("clear", "Removes the talk with the helper of a unit.", &["course", "unit"], &[], &["helper.clear"])),
    ] },
    Edit { name: EDIT_SETTINGS, does: "Changes how the model writes courses for the user.", props: settings_props, acts: &[
        act("set_writing", "Keeps the way, and for the way custom the wishes, for the next courses. Wishes left out stay. Gives what was set before.", &[], &["way", "prefs"], &["remember"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up records to look around with.", props: || json!({}), acts: &[
        act("load", "Adds made-up records: courses, a task, tests and practices.", &[], &[], &["sample.load"]),
        asks(act("clear", "Removes the made-up records. The user's own stay.", &[], &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 9] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("open", "Notes which unit the person has in view, to go on there next time. An assistant has no unit in view."),
    ("session.tick", "Counts the seconds the person has a practice in view."),
    ("session.on", "Puts away the question of the screen whether to end a talk that has left its goals. The talk goes on with `say` either way."),
    ("test.save", "Puts the result as a page with all the right answers into the downloads of the person who presses it. The tools do not give right answers away."),
    ("session.save", "Puts the words of a practice as a file into the downloads of the person who presses it. `ai_practice_sessions` gives the same words."),
    ("topics.find", "Has a model think of topics for a job or an interest. The assistant thinks of them itself and starts one with `person`."),
    ("file.take", "Takes in a file the person dropped on the window. The plugin can open no file outside its own folder, so a tool has none to give it."),
    ("file.put", "Takes in a file the person picked in the window. The plugin can open no file outside its own folder, so a tool has none to give it."),
];

pub const TIME: &str = r"^([01]\d|2[0-3]):[0-5]\d$";

type Reached = (&'static str, &'static [&'static str], &'static [&'static str], &'static str);

/// Every table: the tools that read it, the ones that change it, and what they leave out.
const DATA: [Reached; 16] = [
    ("settings", &[SETTINGS], &[EDIT_SETTINGS], "Of the person it holds how courses are written. The rest is the plugin's own: the language and model of the app, a counter, topics shown lately, and what is folded or sorted on the screen."),
    ("enrolled", &[COURSES], &[EDIT_COURSE, SAMPLE], ""),
    ("units", &[COURSES, UNIT, TASKS, TESTS], &[EDIT_COURSE, EDIT_TASK, EDIT_TEST, SAMPLE], ""),
    ("task_time", &[TASKS], &[EDIT_TASK, EDIT_COURSE], ""),
    ("drafts", &[TASKS], &[EDIT_TASK, EDIT_COURSE], ""),
    ("files", &[TASKS, COURSES], &[EDIT_COURSE], "Text to write a course from is kept as a file too. A file to hand in is picked by the person on the screen: the plugin can open none outside its own folder."),
    ("subs", &[TASKS], &[EDIT_TASK, EDIT_COURSE, SAMPLE], ""),
    ("tests", &[TESTS], &[EDIT_TEST, EDIT_COURSE, SAMPLE], "Right answers are never read out: the person would see them before answering, or before taking the test again."),
    ("sessions", &[SESSIONS, TASKS], &[EDIT_SESSION, EDIT_COURSE, SAMPLE], ""),
    ("messages", &[SESSIONS], &[EDIT_SESSION, EDIT_COURSE, SAMPLE], ""),
    ("questions", &[SESSIONS], &[EDIT_SESSION, SAMPLE], "Right answers and the question behind the open one are never read out."),
    ("scenes", &[SESSIONS], &[EDIT_SESSION, SAMPLE], "The hidden points of each choice are never read out."),
    ("made", &[COURSES, TASKS, TESTS], &[EDIT_COURSE, EDIT_TEST, SAMPLE], "Right answers to its questions are never read out."),
    ("chapters", &[UNIT, COURSES], &[EDIT_COURSE, SAMPLE], ""),
    ("helper", &[HELPER], &[EDIT_HELPER, EDIT_COURSE], "The right answer to a question of the helper is never read out."),
    ("jobs", &[COURSES, TASKS, SESSIONS, HELPER], &[EDIT_COURSE, EDIT_TASK, EDIT_SESSION, EDIT_HELPER], "What the model is working on. Read as `busy`, `error` and `state` of the thing it works on."),
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn text(most: usize, about: &str) -> Value {
    json!({ "type": "string", "maxLength": most, "description": about })
}

fn whole(least: i64, about: &str) -> Value {
    json!({ "type": "integer", "minimum": least, "description": about })
}

fn between(least: i64, most: i64, about: &str) -> Value {
    json!({ "type": "integer", "minimum": least, "maximum": most, "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn array(of: Value, most: usize, about: &str) -> Value {
    json!({ "type": "array", "items": of, "minItems": 1, "maxItems": most, "description": about })
}

fn schema(props: Value, needs: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": needs, "additionalProperties": false })
}

fn course() -> Value {
    text(20, "Key of a course, such as c02 or m1, from ai_practice_courses.")
}

fn unit() -> Value {
    text(20, "Key of a unit, such as read, steps, task or ch1, from ai_practice_courses.")
}

fn session() -> Value {
    whole(1, "Id of a practice, from ai_practice_sessions.")
}

fn option() -> Value {
    one_of(&["1", "2", "3", "4"], "Id of the option the user chose.")
}

fn marks() -> Value {
    array(one_of(&["yes", "some", "no"], "How it went."), 5, "What the user says of each goal, in the order of the goals.")
}

fn person() -> Value {
    text(200, "The user's job or interest, when the topic should be played or taught in that work.")
}

fn topic() -> Value {
    text(crate::practice::TOPIC, "In the user's words.")
}

fn way() -> Value {
    one_of(&["brief", "deep", "custom"], "`custom`: as `prefs` says.")
}

fn prefs() -> Value {
    let mut v = schema(
        json!({
            "aim": one_of(&["core", "deep"], "The core only, or in depth."), "level": one_of(&["easy", "mid", "high"], "How much the user knows already."),
            "start": one_of(&["example", "idea"], "What a chapter begins with."), "shape": one_of(&["text", "picture"], "Running text, or lists and tables."),
            "tone": one_of(&["easy", "formal"], "How it speaks."), "job": text(100, "The user's work."), "extra": text(500, "Anything else the user wishes."),
        }),
        &[],
    );
    v["description"] = json!("Wishes for the way custom. What is left out stays as the user chose it before.");
    v
}

fn courses_props() -> Value {
    json!({
        "course": text(20, "Key of one course. Takes nothing else with it."),
        "text": text(200, "Words in the title, the introduction, the kind of work or a unit."),
        "cats": array(one_of(&["basics", "mail", "doc", "meeting", "talk", "sheet", "sales", "account", "tech", "safety", "made"], "One kind."), 11, "Kinds of work. `made` are courses the model wrote for the user."),
        "mine": flag("true: only the courses the user took in. false: only the others."),
        "status": one_of(&["none", "doing", "done", "failed"], "`failed`: everything is done, and something was not passed."),
        "favorite": flag("true: only favorites."),
        "sort": one_of(&["date", "name"], "`date`: the newest first."),
    })
}

fn course_props() -> Value {
    json!({
        "course": course(), "unit": unit(), "on": flag("true: yes."), "option": option(),
        "topic": topic(), "person": person(), "way": way(), "prefs": prefs(), "source": text(60_000, "Text to write the course from."),
        "part": one_of(&["1", "2", "3", "4", "quiz", "task"], "A chapter by its number, the questions or the task."),
    })
}

fn task_props() -> Value {
    json!({
        "course": course(), "unit": unit(), "text": text(crate::task::LETTERS, "The user's own words, as they gave them."),
        "rev": whole(0, "Number of the draft that is written over."), "session": session(),
        "submission": whole(1, "Id of something handed in, from ai_practice_tasks."), "pass": flag("Whether it is passed."), "score": between(0, 100, "Points."),
        "comment": text(2000, "Words of the user about the grade."), "marks": marks(),
        "limit": between(1, 600, "Minutes from the start of the task."),
        "due": json!({ "type": "string", "format": "date", "description": "Last day, YYYY-MM-DD." }),
        "due_time": json!({ "type": "string", "pattern": TIME, "description": "HH:MM on that day. Without it, the end of the day." }),
        "ends": one_of(&["graded", "sent"], "The unit is finished once it is passed (graded), or as soon as something is handed in (sent). Default: graded."),
    })
}

fn test_props() -> Value {
    json!({
        "course": course(), "option": option(), "n": between(0, 5, "Number of the question."),
        "answer": { "type": ["string", "array", "object"], "description": "The user's own answer, in the shape the question asks for." },
    })
}

fn session_props() -> Value {
    json!({
        "session": session(), "sessions": array(whole(1, "Id of a practice."), MOST, "Ids of practices, from ai_practice_sessions."),
        "kind": one_of(&["role", "drill", "story"], "What to practise with."), "topic": topic(), "person": person(), "course": course(), "unit": unit(),
        "fresh": flag("true: a new talk, although one is open."), "text": text(2000, "What the user says, as they said it."), "option": option(), "marks": marks(),
        "title": text(120, "A new title."), "goals": array(text(200, "One goal."), 5, "What the user aims for."), "scene": text(2000, "What the situation is."),
        "me": text(200, "Who the user is."), "ai": text(200, "Who the other side is."), "prompt": text(8000, "What the other side is told about its part."),
    })
}

fn helper_props() -> Value {
    json!({
        "course": course(), "unit": unit(), "text": text(2000, "The user's question."), "n": whole(0, "Place of the message with the question, from ai_practice_helper."),
        "kind": one_of(&["free", "simple", "short", "quiz"], "`free` (the default): the question in `text`. `simple`: the text in simpler words. `short`: a summary. `quiz`: a question about it."),
        "picked": array(option(), 4, "Ids of the options the user chose."),
    })
}

fn settings_props() -> Value {
    json!({ "way": way(), "prefs": prefs() })
}

impl Edit {
    /// `None` when no action is left for an assistant outside the app, where no card can be shown and no model answers.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !(a.asks || a.inside)).collect();
        if acts.is_empty() {
            return None;
        }
        let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let of: Vec<&str> = acts.iter().flat_map(|a| a.needs.iter().chain(a.may)).copied().collect();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        props.extend(self.taking(&of));
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>());
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    fn taking(&self, names: &[&str]) -> Map<String, Value> {
        let all = (self.props)();
        names.iter().map(|k| (k.to_string(), all[*k].clone())).collect()
    }

    /// The action a call names, once its arguments fit it.
    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let asked = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == asked).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let mut given = args.clone();
        given.as_object_mut().and_then(|m| m.shift_remove("action"));
        fits(&schema(Value::Object(self.taking(&[act.needs, act.may].concat())), act.needs), &given, &format!("`{asked}`"))?;
        Ok(act)
    }
}

/// `outside`: for assistants outside the app.
pub fn list(outside: bool) -> Vec<Value> {
    let look = |l: &Look| {
        let mut tool = json!({ "name": l.name, "annotations": { "readOnlyHint": true }, "description": l.does, "inputSchema": schema((l.props)(), l.needs) });
        if !outside {
            tool["covers"] = json!(l.covers);
        }
        tool
    };
    LOOKS.iter().map(look).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

fn run(app: &Arc<App>, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    if let Some(look) = LOOKS.iter().find(|l| l.name == name) {
        let a = if args.is_null() { &json!({}) } else { args };
        fits(&schema((look.props)(), look.needs), a, &format!("`{name}`"))?;
        return app.read(|x| match name {
            COURSES => answers::courses(x, a),
            UNIT => answers::unit(x, a),
            TASKS => answers::tasks(x, a),
            TESTS => answers::tests(x, a),
            SESSIONS => answers::sessions(x, a),
            HELPER => answers::helper(x, a),
            TOPICS => answers::topics(x, a),
            _ => answers::settings(x),
        });
    }
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if outside && (act.asks || act.inside) {
        let why = if act.asks { "where the user can approve it" } else { "where the app's model answers" };
        return Err(tell(format!("`{}` works only in a conversation inside the app, {why}", act.name)));
    }
    if !act.asks {
        return app.write(|x| acts::run(x, (edit.name, act.name), args));
    }
    app.write(|x| {
        let plan = acts::plan(x, (edit.name, act.name), args, &x.env.lang)?;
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

/// The errors of the screen are locale keys.
fn in_english(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { Fault(e.0, app.env().texts.t("en", &e.1, &[])) } else { e }
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if !outside {
        app.tidy()?;
    }
    run(app, name, args, stamp, outside).map_err(|e| in_english(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &Arc<App>, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || {
        let edit = edit_of(name)?;
        let act = edit.act_of(args)?;
        if !act.asks {
            return Err(tell(format!("`{}` needs no card", act.name)));
        }
        app.read(|x| acts::plan(x, (edit.name, act.name), args, lang))
    };
    let plan = make().map_err(|e| in_english(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
