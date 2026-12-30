//! What an assistant can do here: the same data, actions and rules as the screen. What cannot be taken back, or changes many days at
//! once, shows a card first. The card and the work are one plan, made again when it runs: when the project is no longer as the card
//! showed it, nothing happens.
use crate::app::App;
use crate::board::{Board, Task, items};
use crate::ctx::{Ctx, day_of, iso, same, squeeze};
use crate::day::{self, Day};
use crate::draft::{self, Draft};
use crate::edit::{self, Acts, Did, GOAL_MAX, Moved, NAME_MAX};
use crate::fix::{self, Change, View};
use crate::forecast;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::{copy, db, sample, state};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const PROJECTS: &str = "project_board_projects";
const STATUS: &str = "project_board_status";
const TASKS: &str = "project_board_tasks";
const TASK: &str = "project_board_task";
const TRY: &str = "project_board_try_fixes";
const SETTINGS: &str = "project_board_settings";
const EDIT: &str = "project_board_edit";
/// Tasks in one answer.
const MOST: usize = 100;
const ROWS: usize = edit::ROWS;
/// Titles named on a card.
const NAMED: usize = 5;
const WEEK: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

/// One action of `project_board_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

const ACTS: [Act; 15] = [
    act("create_project", "Makes a project, with a plan of tasks or empty. To plan a goal, do not pick dates: give each task the working days it takes and the tasks that must be finished before it, and the dates are worked out so that one person does one task at a time. Use everything the user listed, keep a task to 5 days or less when possible, link only what really has to wait, end with the task that reaches the goal, leave days to check and correct, match tasks to what people do and spread them. Do not make up costs, laws or names. The answer has the dates and how it fits the goal day.", &[], &["name", "goal", "start", "due", "people", "plan"]),
    act("update_project", "Changes the project, and adds or changes its people, labels and stages. One that is there already, by name, is changed, any other is added.", &[], &["project", "name", "goal", "start", "due", "people", "labels", "stages"]),
    asks(act("remove_from_project", "Removes people, labels or stages. Their tasks stay, without that person or label. The tasks of a stage go to `move_to`.", &[], &["project", "remove_people", "remove_labels", "remove_stages", "move_to"])),
    act("add_tasks", "Adds 1 to 50 tasks.", &["tasks"], &["project"]),
    act("update_tasks", "Changes 1 to 50 tasks: only the fields given. Later tasks that have not begun move behind when days now overlap; the answer lists every task that moved, with its old and new days.", &["updates"], &["project"]),
    act("move_tasks", "Moves tasks to a stage or to another place in it. The last stage means done, and `finish` moves them there.", &["which"], &["project", "stage", "above", "finish"]),
    act("archive_tasks", "Takes tasks off the board. They can be restored.", &["which"], &["project"]),
    act("restore_tasks", "Puts archived tasks back on the board.", &["which"], &["project"]),
    asks(act("apply_fixes", "Makes changes to bring the project back to its goal day, and puts every open task on the day it is expected. Without `changes` only the days slide. First see what they come to with project_board_try_fixes and show it to the user.", &[], &["project", "changes"])),
    asks(act("delete_tasks", "Deletes archived tasks for good.", &["which"], &["project"])),
    asks(act("delete_project", "Deletes a project with all of its tasks for good.", &["project"], &[])),
    act("undo", "Takes back the last change, with the days that moved along. Only one step, and not after a deletion.", &[], &[]),
    asks(act("set_rest_days", "Sets the days of the week nobody works, for all projects. Saved dates stay.", &["rest_days"], &[])),
    act("load_sample", "Adds a made-up project to look around.", &[], &[]),
    asks(act("clear_sample", "Deletes the made-up project. The user's own projects stay.", &[], &[])),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// The screen shows errors in the language of the app. An assistant gets the same ones in English.
fn english(e: Fault) -> Fault {
    let (key, vars) = e.1.split_once('|').unwrap_or((&e.1, "{}"));
    let vars: Value = serde_json::from_str(vars).unwrap_or(Value::Null);
    let text = match key.strip_prefix("error.") {
        None => return e,
        Some("name_needed") => "A name is needed.".into(),
        Some("title_needed") => "A title or text is empty.".into(),
        Some("too_long") => format!("A text is too long. At most {} characters.", vars["n"]),
        Some("bad_date") => "A date is not a real day written YYYY-MM-DD, or `done_on` was given for a task that is not done.".into(),
        Some("due_first") => "`due` of a task is before its `start`.".into(),
        Some("goal_day_first") => "The goal day is before the start of the project.".into(),
        Some("future_done") => "`done_on` can be today at the latest.".into(),
        Some("many_projects") => format!("There can be {} projects at most.", edit::PROJECTS),
        Some("many_tasks") => format!("A project can have {} tasks at most.", edit::TASKS),
        Some("many_rows") => format!("At most {ROWS} tasks in one call."),
        Some("many_people") => format!("A project can have {} people at most.", edit::PEOPLE),
        Some("many_labels") => format!("A project can have {} labels at most.", edit::LABELS),
        Some("many_stages") => format!("A project can have {} stages at most.", edit::STAGES),
        Some("many_before") => format!("A task can wait for {} others at most.", edit::BEFORES),
        Some("many_checks") => format!("A task can have {} steps at most.", edit::CHECKS),
        Some("same_name") => "That name is taken already in this project.".into(),
        Some("stage_fixed") => "The first and the last stage can only be renamed.".into(),
        Some("stage_to") => "The stage still has tasks. Give `move_to`, the stage they go to.".into(),
        Some("loop") => format!("{} already waits for this task, so this task cannot wait for it.", vars["title"]),
        Some("days_off") => "At least one day of the week must be a working day.".into(),
        Some("undo_gone") => "There is nothing to undo.".into(),
        Some("need_dates") => "No open task has dates, so there is no schedule to change.".into(),
        Some("sample_there") => "The sample is there already.".into(),
        Some("gone") => "Something in this call is not there, or is archived.".into(),
        Some("storage") => "The data could not be saved on this computer. Try again.".into(),
        Some(_) => "This did not work. Nothing was changed.".into(),
    };
    tell(text)
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

// ---------- the list ----------

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn prop(k: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let day = |about: &str| json!({ "type": ["string", "null"], "description": format!("YYYY-MM-DD. {about}") });
    let one = |about: &str| json!({ "type": ["integer", "string"], "description": about });
    let one_or_none = |about: &str| json!({ "type": ["integer", "string", "null"], "description": about });
    let list = |items: Value, most: usize, about: &str| json!({ "type": "array", "items": items, "minItems": 1, "maxItems": most, "description": about });
    let any = json!({ "type": ["integer", "string"] });
    let texts = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "maxItems": edit::CHECKS, "description": about });
    let before = json!({ "type": "array", "items": any, "maxItems": edit::BEFORES, "description": "Ids or titles of all tasks that must be finished before this one. In `tasks`, also titles of the same call. Replaces the ones it had." });
    let color = json!({ "type": "integer", "minimum": 0, "maximum": 7, "description": "0 gray, 1 red, 2 orange, 3 yellow, 4 green, 5 teal, 6 blue, 7 purple." });
    let shared = json!({
        "title": text("One thing to do, at most 120 characters."), "note": text("Description."), "stage": one("Id or name of a stage. The first one for a new task."),
        "person": one_or_none("Id or name of someone in the project. null for nobody."), "label": one_or_none("Id or name of a label. null for none."),
        "start": day("First day."), "due": day("Last day. A task with only `start` takes one day."), "before": before, "blocked": text("What it is held up by. Empty when nothing."),
    });
    match k {
        "project" => one("Id or name of a project. The one the user looked at last when left out."),
        "name" => text("Name of the project, at most 40 characters."),
        "goal" => text("What the project is to reach."),
        "start" => {
            json!({ "type": "string", "description": "YYYY-MM-DD. First day of the project. Today when left out." })
        }
        "due" => day("The goal day. null for none."),
        "people" => list(schema(json!({ "name": text("Name."), "new_name": text("To rename. Only for update_project."), "role": text("What the person does.") }), &["name"]), edit::PEOPLE, "The team."),
        "plan" => list(
            schema(
                json!({
                    "title": text("One thing to do."), "label": text("The kind of work. 3 to 6 different ones over the plan."), "days": { "type": "integer", "minimum": 1, "maximum": draft::DAYS, "description": "Working days it takes." },
                    "before": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "maxItems": edit::BEFORES, "description": "Places in this list, from 1, of the tasks that must be finished first." },
                    "person": text("A name from `people`."), "steps": texts("A checklist."),
                }),
                &["title", "days"],
            ),
            edit::TASKS,
            "The tasks in order. No dates.",
        ),
        "labels" => list(schema(json!({ "name": text("Name."), "new_name": text("To rename."), "color": color }), &["name"]), edit::LABELS, "Labels to add or change."),
        "stages" => list(
            schema(json!({ "name": text("Name."), "new_name": text("To rename."), "after": one("Id or name of the stage a new one goes behind."), "shift": { "type": "integer", "enum": [-1, 1], "description": "One place to the left or right." } }), &["name"]),
            edit::STAGES,
            "Stages to add or change. The first and the last can only be renamed.",
        ),
        "remove_people" => list(any, edit::PEOPLE, "Ids or names."),
        "remove_labels" => list(any, edit::LABELS, "Ids or names."),
        "remove_stages" => list(any, edit::STAGES, "Ids or names. Not the first and the last."),
        "move_to" => one("Id or name of the stage that takes the tasks of the removed stages."),
        "tasks" => {
            let mut props = shared;
            props["steps"] = texts("A checklist.");
            list(schema(props, &["title"]), ROWS, "Tasks to add.")
        }
        "updates" => {
            let mut props = shared;
            props["task"] = one("Id or title of the task.");
            props["done_on"] = json!({ "type": "string", "description": "YYYY-MM-DD. The day it was done, for a task that is done." });
            for (key, about) in [("tick", "Steps that are done, by id or text."), ("untick", "Steps that are open again."), ("remove_steps", "Steps to take out.")] {
                props[key] = list(any.clone(), edit::CHECKS, about);
            }
            props["add_steps"] = texts("Steps to add to the checklist.");
            list(schema(props, &["task"]), ROWS, "One entry for each task.")
        }
        "which" => list(any, edit::TASKS, "Ids or titles of tasks."),
        "stage" => one("Id or name of the stage to move to."),
        "above" => one("Id or title of the task they go right above. The bottom when left out."),
        "finish" => json!({ "type": "boolean", "description": "true: they are done." }),
        "changes" => {
            let mut all = list(
                schema(
                    json!({
                        "kind": { "type": "string", "enum": fix::KINDS }, "task": one("Id or title of an open task. Not for `due`."), "days": { "type": "integer", "minimum": 1, "maximum": 20 },
                        "before": one("Id or title of the task it no longer waits for."), "date": text("YYYY-MM-DD."), "person": one("Id or name of someone in the project."),
                    }),
                    &["kind"],
                ),
                ROWS,
                "`days`: the task takes `days` working days from now. `together`: it no longer waits until `before` ends and may begin on the day that one begins. `start`: it begins on `date`, earlier or later than now, but never before the tasks it waits for have ended. `person`: it goes to `person`. `drop`: it is archived. `due`: the goal day becomes `date`. A task in progress takes only `days`, `person` and `drop`.",
            );
            all["minItems"] = json!(0);
            all
        }
        "rest_days" => {
            json!({ "type": "array", "items": { "type": "string", "enum": WEEK }, "maxItems": 6, "description": "All days nobody works. Empty when every day is a working day." })
        }
        _ => json!({ "type": "string" }),
    }
}

fn edit_tool(outside: bool) -> Value {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let line = |a: &&Act| {
        let join = |keys: &[&str]| keys.join("`, `");
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs `{}`.", join(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May have `{}`.", join(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), prop(k));
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let what = "Changes projects and tasks. Everything in one call is done, or nothing.";
    let mut tool = json!({ "name": EDIT, "description": format!("{what}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        tool["ask"] = json!(asking);
    }
    tool
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let read = |name: &str, does: &str, props: Value, need: &[&str]| json!({ "name": name, "description": does, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, need) });
    let try_it = "Shows what changes to the schedule come to, without saving: the expected end before and after, the tasks whose days change and the days everyone has left. Use it to bring a late project back to its goal day: look at project_board_status and project_board_tasks first, begin with tasks that decide the end (`decides_end`), change as little as possible, do not cut checking and testing, and when it cannot be reached honestly, move the goal day. When a task gets shorter, the tasks right behind it move up by themselves; one with `days_apart` was put later on purpose and moves up only with a `start` change. `no_effect` tells which changes move nothing, and why. Then show the result to the user before `apply_fixes` of project_board_edit. Without `changes`, what sliding the days alone comes to.";
    vec![
        read(PROJECTS, "All projects with goal day, progress and expected end. `last_seen` is the one the user looked at last.", json!({}), &[]),
        read(STATUS, "How a project stands: progress, expected end against the goal day, what is late or in danger, the days everyone has left, and its stages, people and labels with their ids. With `text`, a report to send to others.",
            json!({ "project": prop("project"), "text": { "type": "boolean", "description": "true: also the report as text, in the language of the app." } }), &[]),
        read(TASKS, "Finds tasks of a project, at most 100 at a time, with planned and expected days. Without filters, all that are not archived.",
            json!({ "project": prop("project"), "find": { "type": "string", "description": "Part of the title or the description." }, "stage": { "type": ["integer", "string"], "description": "Id or name of a stage." },
                "person": { "type": ["integer", "string", "null"], "description": "Id or name. null for tasks nobody has." }, "label": { "type": ["integer", "string", "null"], "description": "Id or name. null for tasks without one." },
                "due": { "type": "string", "enum": ["late", "week", "none"], "description": "`late`: open and past due. `week`: open and due from today to 7 days from now. `none`: without a due day." },
                "blocked": { "type": "boolean" }, "archived": { "type": "boolean", "description": "true: the archived ones instead." }, "offset": { "type": "integer", "minimum": 0, "description": "Where to go on, from `next_offset`." } }), &[]),
        read(TASK, "One task with everything: description, checklist with ids, the tasks it waits for and the ones that wait for it.", json!({ "task": { "type": ["integer", "string"], "description": "Id or title of the task." }, "project": prop("project") }), &["task"]),
        read(TRY, try_it, json!({ "project": prop("project"), "changes": prop("changes") }), &[]),
        read(SETTINGS, "Today and the days of the week nobody works.", json!({}), &[]),
        edit_tool(outside),
    ]
}

// ---------- names ----------

/// An id, or a name that only one has: written in full, or else a part of it.
fn pick(v: &Value, what: &str, all: &[(i64, String, String)]) -> Out<i64> {
    let said = v.as_str().map(squeeze).unwrap_or_default();
    let ask = |many: Vec<&(i64, String, String)>| {
        let list: Vec<String> = many.iter().take(20).map(|(id, name, about)| if about.is_empty() { format!("{id} \"{name}\"") } else { format!("{id} \"{name}\" ({about})") }).collect();
        Err(tell(format!("\"{said}\" fits more than one {what}. Ask the user which one, then use its id: {}", list.join("; "))))
    };
    if !said.is_empty() {
        let low = said.to_lowercase();
        let full: Vec<_> = all.iter().filter(|a| same(&a.1, &said)).collect();
        let part: Vec<_> = all.iter().filter(|a| a.1.to_lowercase().contains(&low)).collect();
        for found in [full, part] {
            match found[..] {
                [] => {}
                [one] => return Ok(one.0),
                _ => return ask(found),
            }
        }
    }
    let id = v.as_i64().or_else(|| said.parse().ok());
    if let Some(one) = id.and_then(|id| all.iter().find(|a| a.0 == id)) {
        return Ok(one.0);
    }
    let there: Vec<&str> = all.iter().take(20).map(|a| a.1.as_str()).collect();
    let list = if there.is_empty() { "There is none.".into() } else { format!("There is: {}{}", there.join("; "), if all.len() > 20 { " and more." } else { "." }) };
    Err(tell(format!("No {what} {v}. {list}")))
}

/// The project named, else the one of the first task given by id, else the one the user looked at last.
fn project_of(c: &Connection, args: &Value, first: Option<&Value>) -> Out<i64> {
    if !args["project"].is_null() {
        let all = db::all(c, "SELECT id, name, coalesce('goal day ' || due, '') FROM projects ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        return pick(&args["project"], "project", &all);
    }
    if let Some(id) = first.and_then(Value::as_i64) {
        return edit::project_of(c, "tasks", id).map_err(|_| tell(format!("No task {id}. Find ids with {TASKS}.")));
    }
    state::seen(c)?.ok_or_else(|| tell("There is no project yet. Make one with `create_project`."))
}

fn person_in(b: &Board, v: &Value) -> Out<i64> {
    pick(v, "person", &b.people.iter().map(|p| (p.id, p.name.clone(), p.role.clone())).collect::<Vec<_>>())
}

fn label_in(b: &Board, v: &Value) -> Out<i64> {
    pick(v, "label", &b.labels.iter().map(|l| (l.id, l.name.clone(), String::new())).collect::<Vec<_>>())
}

fn stage_in(b: &Board, v: &Value) -> Out<i64> {
    pick(v, "stage", &b.stages.iter().map(|s| (s.id, s.name.clone(), String::new())).collect::<Vec<_>>())
}

fn task_in(b: &Board, v: &Value, archived: bool) -> Out<i64> {
    let about = |t: &Task| [Some(b.stages[b.stage_at(t.stage)].name.clone()), t.due.map(|d| format!("due {}", day::write(d)))].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let all: Vec<_> = b.tasks.iter().filter(|t| t.live() != archived).map(|t| (t.id, t.title.clone(), about(t))).collect();
    pick(v, if archived { "archived task" } else { "task" }, &all)
}

fn tasks_in(b: &Board, v: &Value, archived: bool) -> Out<Vec<i64>> {
    let mut out = vec![];
    for one in items(v) {
        let id = task_in(b, one, archived)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    if out.is_empty() { Err(tell("`which` must hold the id or title of at least one task.")) } else { Ok(out) }
}

/// Leaves out what is empty, to keep answers short.
fn lean(v: Value) -> Value {
    let Value::Object(m) = v else { return v };
    m.into_iter().filter(|(_, v)| !(v.is_null() || v == "" || v == &json!([]) || v == &json!(false))).collect::<Map<_, _>>().into()
}

// ---------- reading ----------

fn projects(c: &Connection, ctx: &Ctx) -> Rpc {
    let seen = state::seen(c)?;
    let mut rows = vec![];
    for id in db::all(c, "SELECT id FROM projects ORDER BY id", [], |r| r.get::<_, i64>(0))? {
        let b = Board::load(c, id)?;
        let view = View::of(&b, &ctx.cal);
        let s = forecast::status(&b, &view.g, ctx, &view.dates);
        rows.push(json!({ "id": id, "name": b.name, "goal_day": iso(b.due), "percent": s.percent, "done": s.done, "tasks": s.total, "expected_end": iso(s.finish),
            "days_late": s.gap, "sample": b.sample, "last_seen": seen == Some(id) }));
    }
    done(format!("{} projects.", rows.len()), json!({ "projects": rows, "note": "`days_late`: working days the project ends after its goal day. Below zero: days to spare." }))
}

fn status(b: &Board, ctx: &Ctx, args: &Value) -> Rpc {
    let view = View::of(b, &ctx.cal);
    let s = forecast::status(b, &view.g, ctx, &view.dates);
    let people: Vec<Value> =
        s.people.iter().map(|p| json!({ "id": p.id, "name": p.id.map_or("(nobody)", |_| p.name.as_str()), "role": p.id.and_then(|id| b.person(id)).map(|p| &p.role), "open_tasks": p.open, "days_left": p.days, "late_tasks": p.late, "days_with_two_tasks": p.overlap })).collect();
    let mut out = json!({
        "project": { "id": b.id, "name": b.name }, "goal": b.goal, "start": day::write(b.start), "goal_day": iso(b.due), "expected_end": iso(s.finish), "days_late": s.gap, "sample": b.sample,
        "percent": s.percent, "done": s.done, "tasks": s.total, "due_before_today": { "done": s.should.0, "tasks": s.should.1 }, "all_done": s.all_done(), "last_done": iso(s.last_done),
        "attention": s.spots.iter().map(|s| lean(json!({ "kind": s.kind, "text": s.text, "task": s.task, "person": s.person }))).collect::<Vec<_>>(),
        "people": people, "labels": b.labels.iter().map(|l| json!({ "id": l.id, "name": l.name })).collect::<Vec<_>>(),
        "stages": b.stages.iter().map(|s| json!({ "id": s.id, "name": s.name, "tasks": b.live().filter(|t| t.stage == Some(s.id)).count() })).collect::<Vec<_>>(),
    });
    if args["text"] == true {
        out["text"] = json!(copy::status(b, ctx));
    }
    let end = match (s.finish, s.gap) {
        (Some(d), Some(n)) if n > 0 => format!(" Expected end {}, {n} working days after the goal day.", day::write(d)),
        (Some(d), _) => format!(" Expected end {}.", day::write(d)),
        _ => String::new(),
    };
    done(format!("{}: {} of {} tasks done ({}%).{end}", b.name, s.done, s.total, s.percent), out)
}

fn row(view: &View, ctx: &Ctx, t: &Task) -> Value {
    let b = view.b;
    let dates = view.dates.get(&t.id);
    lean(json!({
        "id": t.id, "title": t.title, "stage": b.stages[b.stage_at(t.stage)].name, "person": t.person.and_then(|p| b.person(p)).map(|p| &p.name), "label": t.label.and_then(|l| b.label(l)).map(|l| &l.name),
        "start": iso(t.begin()), "due": iso(t.due), "days": t.span(&ctx.cal.off), "expected_start": iso(dates.map(|d| d.0)), "expected_end": iso(dates.map(|d| d.1)),
        "days_late": t.due.filter(|_| t.live() && !b.done(t)).map(|d| ctx.cal.late(d)).filter(|n| *n > 0), "waits_for": view.g.before.get(&t.id),
        "days_apart": Some(t).filter(|t| t.live() && !b.done(t)).and_then(|t| forecast::apart(b, &view.g, &ctx.cal.off, t)).filter(|n| *n > 0), "steps_done": t.ticks(), "blocked": t.blocked,
        "done": t.live() && b.done(t), "done_on": iso(t.done_on), "archived_on": iso(t.archived_on),
    }))
}

fn tasks(b: &Board, ctx: &Ctx, args: &Value) -> Rpc {
    let cal = &ctx.cal;
    let view = View::of(b, cal);
    let given = |k: &str, of: &dyn Fn(&Board, &Value) -> Out<i64>| -> Out<Option<Option<i64>>> {
        match args.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(v) => of(b, v).map(|id| Some(Some(id))),
        }
    };
    let (stage, person, label) = (given("stage", &stage_in)?.flatten(), given("person", &person_in)?, given("label", &label_in)?);
    let (find, archived) = (squeeze(&s(args, "find")).to_lowercase(), args["archived"] == true);
    let due = args["due"].as_str().unwrap_or_default();
    let week = day::plus(cal.today, 7);
    let fits = |t: &&Task| {
        let open = !b.done(t);
        t.live() != archived
            && (find.is_empty() || t.title.to_lowercase().contains(&find) || t.note.to_lowercase().contains(&find))
            && stage.is_none_or(|s| t.stage == Some(s))
            && person.is_none_or(|p| t.person == p)
            && label.is_none_or(|l| t.label == l)
            && args["blocked"].as_bool().is_none_or(|yes| yes != t.blocked.is_empty())
            && match due {
                "late" => open && t.due.is_some_and(|d| d < cal.today),
                "week" => open && t.due.is_some_and(|d| d >= cal.today && d <= week),
                "none" => t.due.is_none(),
                _ => true,
            }
    };
    let all: Vec<&Task> = if archived { b.tasks.iter().collect() } else { state::ordered(b) };
    let found: Vec<&Task> = all.into_iter().filter(fits).collect();
    let spine = forecast::spine(b, &view.g, cal, &view.dates);
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let rows: Vec<Value> = found
        .iter()
        .skip(offset)
        .take(MOST)
        .map(|t| {
            let mut v = row(&view, ctx, t);
            if spine.contains(&t.id) {
                v["decides_end"] = json!(true);
            }
            v
        })
        .collect();
    let next = (offset + rows.len() < found.len()).then_some(offset + rows.len());
    done(format!("{} tasks in {}.", found.len(), b.name), json!({ "project": { "id": b.id, "name": b.name }, "found": found.len(), "tasks": rows, "next_offset": next }))
}

fn task(b: &Board, ctx: &Ctx, id: i64) -> Rpc {
    let view = View::of(b, &ctx.cal);
    let t = b.task(id)?;
    let titles = |ids: Option<&Vec<i64>>| ids.into_iter().flatten().filter_map(|p| b.task(*p).ok()).map(|p| json!({ "id": p.id, "title": p.title, "done": b.done(p) })).collect::<Vec<_>>();
    let mut out = row(&view, ctx, t);
    out["project"] = json!({ "id": b.id, "name": b.name });
    out["note"] = json!(t.note);
    out["waits_for"] = json!(titles(view.g.before.get(&id)));
    out["waited_for_by"] = json!(titles(view.g.after.get(&id)));
    out["steps"] = json!(t.checks.iter().map(|c| json!({ "id": c.id, "text": c.text, "done": c.done })).collect::<Vec<_>>());
    done(format!("{}.", t.title), out)
}

/// The changes an assistant asks for. One that cannot be made stops all, with the reason.
fn changes_in(b: &Board, ctx: &Ctx, args: &Value) -> Out<Vec<Change>> {
    let view = View::of(b, &ctx.cal);
    let mut out = vec![];
    for (i, v) in items(&args["changes"]).enumerate() {
        let wrong = |why: String| tell(format!("Change {}: {why}. Nothing was changed.", i + 1));
        let need = |k: &str| {
            if v[k].is_null() { Err(wrong(format!("`{k}` is missing"))) } else { Ok(&v[k]) }
        };
        let date = || need("date").and_then(|d| day_of(d).ok().flatten().ok_or_else(|| wrong("`date` must be a day as YYYY-MM-DD".into())));
        let task = || need("task").and_then(|t| task_in(b, t, false));
        let change = match v["kind"].as_str().unwrap_or_default() {
            "days" => Change::Days(task()?, need("days")?.as_i64().unwrap_or(0)),
            "together" => Change::Together(task()?, task_in(b, need("before")?, false)?),
            "start" => Change::Start(task()?, date()?),
            "person" => Change::Person(task()?, person_in(b, need("person")?)?),
            "drop" => Change::Drop(task()?),
            "due" => Change::Due(date()?),
            _ => {
                return Err(wrong(format!("`kind` must be one of: {}", fix::KINDS.join(", "))));
            }
        };
        fix::check(&view, &ctx.cal, &change).map_err(wrong)?;
        out.push(change);
    }
    match (0..out.len()).find(|i| fix::clash(&out, *i)) {
        Some(i) => Err(tell(format!("Change {}: another change has the same kind for this task, or drops it. Nothing was changed.", i + 1))),
        None => Ok(out),
    }
}

/// The changes that move nothing, each with the reason.
fn no_effect(b: &Board, ctx: &Ctx, changes: &[Change]) -> Vec<Value> {
    let view = View::of(b, &ctx.cal);
    let one = |i: usize| json!({ "change": i + 1, "why": fix::why_idle(&view, &ctx.cal, changes, i) });
    (0..changes.len()).filter(|i| fix::idle(&view, &ctx.cal, changes, *i)).map(one).collect()
}

fn counted(b: &Board, ctx: &Ctx, changes: &[Change]) -> Value {
    let n = fix::count(b, &ctx.cal, changes);
    let people: Vec<Value> = n.people.iter().map(|(id, name, was, now)| json!({ "id": id, "name": name, "days_left_before": was, "days_left_after": now })).collect();
    json!({ "project": { "id": b.id, "name": b.name }, "end_before": iso(n.was), "end_after": iso(n.now), "goal_day": iso(n.board.due), "days_late_after": n.gap, "moved": n.moved.iter().map(Moved::json).collect::<Vec<_>>(), "people": people, "no_effect": no_effect(b, ctx, changes) })
}

// ---------- changing ----------

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

fn quiet(work: Work) -> Plan {
    Plan { title: String::new(), rows: vec![], stamp: String::new(), work }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn told(said: String, did: &Did) -> Rpc {
    let b = &did.board;
    let said = if did.undo.is_none() && did.moved.is_empty() && did.ids.is_empty() { format!("{said} (Nothing is different from before.)") } else { said };
    done(said, lean(json!({ "project": { "id": b.id, "name": b.name }, "ids": did.ids, "moved": did.moved.iter().map(Moved::json).collect::<Vec<_>>(), "notes": did.notes, "can_undo": did.undo.is_some() })))
}

/// `args` with names turned into ids, as the screen would send it.
fn fields(b: &Board, v: &Value, titles: &[String], own: Option<usize>) -> Out<Value> {
    let mut out = Map::new();
    for (from, to) in [("title", "title"), ("note", "note"), ("start", "start"), ("due", "due"), ("blocked", "blocked"), ("done_on", "doneOn"), ("steps", "checks")] {
        if let Some(x) = v.get(from) {
            out.insert(to.into(), x.clone());
        }
    }
    let mut named = |k: &str, of: &dyn Fn(&Board, &Value) -> Out<i64>| -> Out<()> {
        if let Some(x) = v.get(k) {
            out.insert(k.into(), if x.is_null() { Value::Null } else { json!(of(b, x)?) });
        }
        Ok(())
    };
    named("stage", &stage_in)?;
    named("person", &person_in)?;
    named("label", &label_in)?;
    if let Some(all) = v["before"].as_array() {
        let one = |x: &Value| {
            let said = x.as_str().unwrap_or_default();
            let here: Vec<usize> = (0..titles.len()).filter(|i| Some(*i) != own && !said.trim().is_empty() && same(&titles[*i], said)).collect();
            let there = b.live().any(|t| same(&t.title, said));
            match here[..] {
                [] => task_in(b, x, false).map(|id| json!(id)),
                [i] if !there => Ok(json!({ "row": i })),
                _ => Err(tell(format!("\"{said}\" in `before` is the title of more than one task. Use an id."))),
            }
        };
        out.insert("before".into(), Value::Array(all.iter().map(one).collect::<Out<_>>()?));
    }
    Ok(Value::Object(out))
}

fn ticks(b: &mut Board, task: i64, v: &Value) -> Out<()> {
    let all: Vec<(i64, String, String)> = b.task(task)?.checks.iter().map(|c| (c.id, c.text.clone(), String::new())).collect();
    for (key, done) in [("tick", Some(true)), ("untick", Some(false)), ("remove_steps", None)] {
        for one in items(&v[key]) {
            let id = pick(one, "step", &all)?;
            match done {
                Some(done) => edit::set_check(b, id, &json!({ "done": done }))?,
                None => edit::delete_check(b, id)?,
            }
        }
    }
    if v["add_steps"].as_array().is_some_and(|a| !a.is_empty()) { edit::add_check(b, task, &v["add_steps"], &mut Acts::default()) } else { Ok(()) }
}

/// Changes the one of that name, or adds it.
fn add_or_set(b: &mut Board, args: &Value) -> Out<()> {
    let renamed = |v: &Value| {
        let mut f = v.clone();
        f["name"] = v["new_name"].clone();
        f
    };
    let acts = &mut Acts::default();
    let name = |v: &Value| s(v, "name");
    for v in items(&args["people"]) {
        match b.people.iter().find(|p| same(&p.name, &name(v))).map(|p| p.id) {
            Some(id) => edit::set_person(b, id, &renamed(v))?,
            None => edit::add_person(b, v, acts)?,
        }
    }
    for v in items(&args["labels"]) {
        match b.labels.iter().find(|l| same(&l.name, &name(v))).map(|l| l.id) {
            Some(id) => edit::set_label(b, id, &renamed(v))?,
            None => edit::add_label(b, v, acts)?,
        }
    }
    for v in items(&args["stages"]) {
        let id = match b.stages.iter().find(|x| same(&x.name, &name(v))).map(|x| x.id) {
            Some(id) => {
                if !v["new_name"].is_null() {
                    edit::rename_stage(b, id, &v["new_name"])?;
                }
                id
            }
            None => {
                let after = if v["after"].is_null() { None } else { Some(stage_in(b, &v["after"])?) };
                edit::add_stage(b, &json!({ "name": v["name"], "after": after }), acts)?;
                acts.ids[acts.ids.len() - 1]
            }
        };
        if let Some(by) = v["shift"].as_i64() {
            edit::move_stage(b, id, by)?;
        }
    }
    Ok(())
}

fn create(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let people = edit::people_in(&args["people"])?;
    let (start, due) = draft::days(ctx, args)?;
    let goal = crate::ctx::lines(&args["goal"], GOAL_MAX)?;
    let named = crate::ctx::line(&args["name"], NAME_MAX)?;
    let name = if named.is_empty() { crate::ctx::clip(goal.lines().next().unwrap_or_default(), NAME_MAX) } else { named };
    let base = Draft { name: crate::ctx::needed(name, "error.name_needed")?, goal, start, due, people, items: vec![] };
    let plan: Vec<&Value> = items(&args["plan"]).collect();
    let mut rows = vec![];
    for (i, v) in plan.iter().enumerate() {
        let wrong = |why: &str| tell(format!("Task {} of `plan`: {why}. Nothing was made.", i + 1));
        let place = |p: &Value| p.as_u64().is_some_and(|p| p >= 1 && p as usize <= plan.len() && p as usize != i + 1);
        if !items(&v["before"]).all(place) {
            return Err(wrong("`before` must hold places of other tasks in the list, from 1"));
        }
        if !v["days"].as_i64().is_some_and(|d| (1..=draft::DAYS).contains(&d)) {
            return Err(wrong("`days` must be 1 to 20"));
        }
        let who = s(v, "person");
        if !who.is_empty() && base.who(&who).is_none() {
            return Err(wrong(&format!("\"{who}\" is not in `people`")));
        }
        rows.push(json!({ "no": i + 1, "title": v["title"], "label": v["label"], "days": v["days"], "person": who, "before": v["before"], "checks": v["steps"] }));
    }
    let d = base.save(&json!({ "tasks": rows }))?;
    let b = draft::start(c, ctx, &d)?;
    state::look(c, Some(b.id), Some(if rows.is_empty() { "board" } else { "timeline" }))?;
    let (end, gap) = (d.finish(ctx), d.gap(ctx));
    let tasks: Vec<Value> = b.tasks.iter().map(|t| json!({ "id": t.id, "title": t.title, "start": iso(t.start), "due": iso(t.due), "person": t.person.and_then(|p| b.person(p)).map(|p| &p.name) })).collect();
    let said = match gap {
        Some(n) if n > 0 => format!("{} was made with {} tasks. It ends {n} working days after the goal day.", b.name, tasks.len()),
        _ => format!("{} was made with {} tasks.", b.name, tasks.len()),
    };
    done(said, json!({ "project": { "id": b.id, "name": b.name }, "start": day::write(b.start), "goal_day": iso(b.due), "end": iso(end), "days_late": gap, "tasks": tasks }))
}

/// The first few, and how many more.
fn short(ctx: &Ctx, all: &[String]) -> String {
    let mut lines: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        lines.push(ctx.count("card.more", (all.len() - NAMED) as i64));
    }
    lines.join("\n")
}

fn remove_plan<'a>(ctx: &'a Ctx, b: &Board, args: &Value) -> Out<Plan<'a>> {
    let ids = |k: &str, of: &dyn Fn(&Board, &Value) -> Out<i64>| items(&args[k]).map(|v| of(b, v)).collect::<Out<Vec<i64>>>();
    let (people, labels, stages) = (ids("remove_people", &person_in)?, ids("remove_labels", &label_in)?, ids("remove_stages", &stage_in)?);
    let to = if args["move_to"].is_null() { None } else { Some(stage_in(b, &args["move_to"])?) };
    if people.is_empty() && labels.is_empty() && stages.is_empty() {
        return Err(tell("Give `remove_people`, `remove_labels` or `remove_stages`."));
    }
    let mut rows = vec![(ctx.say("card.project", &[]), b.name.clone())];
    let names = [
        ("card.people", people.iter().filter_map(|id| b.person(*id)).map(|p| p.name.clone()).collect::<Vec<_>>()),
        ("card.labels", labels.iter().filter_map(|id| b.label(*id)).map(|l| l.name.clone()).collect()),
        ("card.stages", b.stages.iter().filter(|s| stages.contains(&s.id)).map(|s| s.name.clone()).collect()),
    ];
    for (key, all) in names {
        if !all.is_empty() {
            rows.push((ctx.say(key, &[]), all.join("\n")));
        }
    }
    let mark = stamp(&(b.id, b.rev, &people, &labels, &stages, to));
    let remove = move |b: &mut Board| -> Out<()> {
        people.iter().try_for_each(|id| edit::delete_person(b, *id))?;
        labels.iter().try_for_each(|id| edit::delete_label(b, *id))?;
        stages.iter().try_for_each(|id| edit::delete_stage(b, &ctx.cal, *id, to))
    };
    // What cannot be done is told now, not after the user approved it.
    remove(&mut b.clone())?;
    let id = b.id;
    let work: Work = Box::new(move |c| told("Removed.".into(), &edit::edit(c, ctx, id, true, |b, _| remove(b))?));
    Ok(Plan { title: ctx.say("card.remove", &[]), rows, stamp: mark, work })
}

fn fixes_plan<'a>(ctx: &'a Ctx, b: &Board, args: &Value) -> Out<Plan<'a>> {
    fix::need_dates(b)?;
    let changes = changes_in(b, ctx, args)?;
    let n = fix::count(b, &ctx.cal, &changes);
    let (view, idle) = (View::of(b, &ctx.cal), no_effect(b, ctx, &changes));
    let texts: Vec<String> = changes.iter().map(|c| c.text(&view, ctx)).collect();
    let day = |d: Option<Day>| d.map_or_else(|| ctx.say("common.none", &[]), |d| ctx.day(d));
    let gap = n.gap.map(|g| format!(" ({})", ctx.gap(g))).unwrap_or_default();
    let rows = vec![
        (ctx.say("card.project", &[]), b.name.clone()),
        (ctx.say("card.changes", &[]), if texts.is_empty() { ctx.say("card.only_slide", &[]) } else { texts.join("\n") }),
        (ctx.say("card.finish", &[]), format!("{} → {}{gap}", day(n.was), day(n.now))),
        (ctx.say("card.tasks", &[]), ctx.count("unit.tasks", n.moved.len() as i64)),
    ];
    let mark = stamp(&(b.id, b.rev, day::write(ctx.cal.today), &ctx.cal.off.0, format!("{changes:?}")));
    let id = b.id;
    let work: Work = Box::new(move |c| {
        let did = edit::edit(c, ctx, id, true, |b, _| fix::apply(b, &ctx.cal, &changes))?;
        let end = |d: Option<Day>| d.map_or_else(|| "none".into(), day::write);
        let said = if n.was == n.now { format!("still {}", end(n.now)) } else { format!("{} → {}", end(n.was), end(n.now)) };
        let mut out = told(format!("The schedule was changed. Expected end: {said}."), &did)?;
        out["result"]["no_effect"] = json!(idle);
        (out["result"]["end_before"], out["result"]["end_after"], out["result"]["days_late_after"]) = (iso(n.was), iso(n.now), json!(n.gap));
        Ok(out)
    });
    Ok(Plan { title: ctx.say("card.apply", &[]), rows, stamp: mark, work })
}

fn delete_project_plan<'a>(ctx: &Ctx, b: &Board, title: &str, more: Option<(String, String)>) -> Plan<'a> {
    let mut rows = vec![(ctx.say("card.project", &[]), b.name.clone()), (ctx.say("card.with", &[]), ctx.count("unit.tasks", b.tasks.len() as i64))];
    rows.extend(more);
    let (id, name) = (b.id, b.name.clone());
    let work: Work = Box::new(move |c| {
        sample::delete_project(c, id)?;
        done(format!("{name} was deleted."), json!({ "deleted": id }))
    });
    Plan { title: ctx.say(title, &[]), rows, stamp: stamp(&(b.id, b.rev)), work }
}

/// What an action would do now. The card is in the language of `ctx`.
fn plan<'a>(app: &'a App, c: &Connection, ctx: &'a Ctx, args: &'a Value) -> Out<(&'static Act, Plan<'a>)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    if let Some(k) = act.needs.iter().find(|k| args[**k].is_null()) {
        return Err(tell(format!("`{name}` needs `{k}`.")));
    }
    let board = |first: Option<&Value>| Board::load(c, project_of(c, args, first)?);
    let which = |archived: bool| -> Out<(i64, Vec<i64>)> {
        let b = board(args["which"].get(0))?;
        Ok((b.id, tasks_in(&b, &args["which"], archived)?))
    };
    let plan = match name {
        "create_project" => quiet(Box::new(move |c| create(c, ctx, args))),
        "update_project" => {
            let id = board(None)?.id;
            quiet(Box::new(move |c| {
                let did = edit::edit(c, ctx, id, true, |b, _| {
                    edit::set_project(b, args)?;
                    add_or_set(b, args)
                })?;
                told("The project was changed.".into(), &did)
            }))
        }
        "remove_from_project" => remove_plan(ctx, &board(None)?, args)?,
        "add_tasks" => {
            let b = board(None)?;
            let titles: Vec<String> = items(&args["tasks"]).map(|t| s(t, "title")).collect();
            let rows = items(&args["tasks"]).enumerate().map(|(i, v)| fields(&b, v, &titles, Some(i))).collect::<Out<Vec<Value>>>()?;
            quiet(Box::new(move |c| {
                let did = edit::edit(c, ctx, b.id, true, |b, acts| edit::add_tasks(b, &ctx.cal, &json!(rows), acts))?;
                told(format!("{} tasks were added.", did.ids.len()), &did)
            }))
        }
        "update_tasks" => {
            let b = board(args["updates"][0].get("task"))?;
            let rows: Vec<&Value> = items(&args["updates"]).collect();
            if rows.is_empty() || rows.len() > ROWS {
                return Err(tell(format!("`updates` must hold 1 to {ROWS} entries.")));
            }
            let all = rows.iter().map(|v| Ok((task_in(&b, &v["task"], false)?, fields(&b, v, &[], None)?, *v))).collect::<Out<Vec<(i64, Value, &Value)>>>()?;
            quiet(Box::new(move |c| {
                let did = edit::edit(c, ctx, b.id, true, |b, acts| {
                    all.iter().try_for_each(|(id, f, v)| {
                        edit::set_task(b, &ctx.cal, *id, f, acts)?;
                        ticks(b, *id, v)
                    })
                })?;
                told(format!("{} tasks were changed.", all.len()), &did)
            }))
        }
        "move_tasks" => {
            let b = board(args["which"].get(0))?;
            let ids = tasks_in(&b, &args["which"], false)?;
            let above = if args["above"].is_null() { None } else { Some(task_in(&b, &args["above"], false)?) };
            let stage = if args["finish"] == true { Some(b.last()) } else if args["stage"].is_null() { None } else { Some(stage_in(&b, &args["stage"])?) };
            if stage.is_none() && above.is_none() {
                return Err(tell("Give `stage`, `above` or `finish`."));
            }
            quiet(Box::new(move |c| {
                let did = edit::edit(c, ctx, b.id, true, |b, acts| edit::move_tasks(b, &ctx.cal, &ids, stage, above, acts))?;
                told(format!("{} tasks were moved.", ids.len()), &did)
            }))
        }
        "archive_tasks" => {
            let (id, ids) = which(false)?;
            quiet(Box::new(move |c| told(format!("{} tasks were archived.", ids.len()), &edit::edit(c, ctx, id, true, |b, _| edit::archive_tasks(b, &ctx.cal, &ids))?)))
        }
        "restore_tasks" => {
            let (id, ids) = which(true)?;
            quiet(Box::new(move |c| told(format!("{} tasks were restored.", ids.len()), &edit::edit(c, ctx, id, true, |b, _| edit::restore_tasks(b, &ids))?)))
        }
        "apply_fixes" => fixes_plan(ctx, &board(items(&args["changes"]).find_map(|v| v.get("task").filter(|t| t.is_i64())))?, args)?,
        "delete_tasks" => {
            let b = board(args["which"].get(0))?;
            let ids = tasks_in(&b, &args["which"], true).map_err(|e| tell(format!("{} Only archived tasks can be deleted: archive them first.", e.1)))?;
            let titles: Vec<String> = ids.iter().filter_map(|id| b.task(*id).ok()).map(|t| t.title.clone()).collect();
            let rows = vec![(ctx.say("card.project", &[]), b.name.clone()), (ctx.say("card.which", &[]), short(ctx, &titles))];
            let mark = stamp(&(b.id, b.rev, &ids));
            let work: Work = Box::new(move |c| {
                edit::edit(c, ctx, b.id, false, |b, _| edit::delete_tasks(b, &ids))?;
                done(format!("{} tasks were deleted.", ids.len()), json!({ "deleted": ids }))
            });
            Plan { title: ctx.say("card.delete_tasks", &[]), rows, stamp: mark, work }
        }
        "delete_project" => delete_project_plan(ctx, &board(None)?, "card.delete_project", None),
        "undo" => quiet(Box::new(|c| {
            let did = edit::undo(c, None)?;
            done(format!("The last change of {} was undone.", did.board.name), lean(json!({ "project": { "id": did.board.id, "name": did.board.name }, "moved": did.moved.iter().map(Moved::json).collect::<Vec<_>>() })))
        })),
        "set_rest_days" => {
            let said = items(&args["rest_days"]).map(|d| WEEK.iter().position(|w| d == w)).collect::<Option<Vec<_>>>();
            let mut off = said.filter(|_| args["rest_days"].is_array()).ok_or_else(|| tell(format!("`rest_days` must hold days of the week: {}", WEEK.join(", "))))?;
            off.sort_unstable();
            off.dedup();
            if off.len() > 6 {
                return Err(crate::rpc::user("error.days_off"));
            }
            let told = ctx.list("date.weekdays");
            // A card must never hide which days it is about.
            let names = if told.len() == 7 { told } else { WEEK.map(String::from).to_vec() };
            let list = |days: &mut dyn Iterator<Item = usize>| {
                let all: Vec<&str> = days.filter_map(|d| names.get(d)).map(String::as_str).collect();
                if all.is_empty() { ctx.say("common.none", &[]) } else { all.join(", ") }
            };
            let row = format!("{} → {}", list(&mut ctx.cal.off.0.iter().map(|d| *d as usize)), list(&mut off.iter().copied()));
            let mark = stamp(&(&ctx.cal.off.0, &off));
            let work: Work = Box::new(move |c| {
                app.set_rest(c, &json!(off))?;
                done("The days off were changed.", json!({ "rest_days": off.iter().map(|d| WEEK[*d]).collect::<Vec<_>>() }))
            });
            Plan { title: ctx.say("card.rest", &[]), rows: vec![(ctx.say("card.days", &[]), row)], stamp: mark, work }
        }
        "load_sample" => quiet(Box::new(move |c| {
            let id = sample::load(c, ctx)?;
            state::look(c, Some(id), Some("timeline"))?;
            done("The sample was added. It is made up.", json!({ "project": id }))
        })),
        _ => {
            let id = sample::find(c)?.ok_or_else(|| tell("There is no sample to remove."))?;
            let more = (ctx.say("card.touched", &[]), ctx.count("unit.tasks", sample::touched(c)?));
            delete_project_plan(ctx, &Board::load(c, id)?, "card.clear_sample", Some(more))
        }
    };
    Ok((act, plan))
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let read = |work: &dyn Fn(&Board, &Ctx) -> Rpc, first: Option<&Value>| app.read(|c, ctx| work(&Board::load(c, project_of(c, args, first)?)?, ctx));
    match name {
        PROJECTS => return app.read(projects),
        STATUS => return read(&|b, ctx| status(b, ctx, args), None),
        TASKS => return read(&|b, ctx| tasks(b, ctx, args), None),
        TASK => {
            let one = |b: &Board, ctx: &Ctx| {
                // Also an archived one, when none on the board fits.
                let id = task_in(b, &args["task"], false).or_else(|e| task_in(b, &args["task"], true).map_err(|_| e))?;
                task(b, ctx, id)
            };
            return read(&one, args.get("task"));
        }
        TRY => {
            let one = |b: &Board, ctx: &Ctx| {
                fix::need_dates(b)?;
                let out = counted(b, ctx, &changes_in(b, ctx, args)?);
                let day = |k: &str| out[k].as_str().unwrap_or("none").to_string();
                done(format!("Expected end {} → {}. Nothing was saved.", day("end_before"), day("end_after")), out)
            };
            return read(&one, items(&args["changes"]).find_map(|v| v.get("task").filter(|t| t.is_i64())));
        }
        SETTINGS => {
            let off = app.read(|_, ctx| Ok(ctx.cal.off.0.clone()))?;
            let names: Vec<&str> = off.iter().map(|d| WEEK[*d as usize]).collect();
            return done(format!("Nobody works on: {}.", if names.is_empty() { "no day".into() } else { names.join(", ") }), json!({ "today": day::write(day::today()), "rest_days": names }));
        }
        EDIT => {}
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }
    app.write(|c| {
        let ctx = app.ctx(c)?;
        let (act, plan) = plan(app, c, &ctx, args)?;
        if act.asks && outside {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it.", act.name)));
        }
        if act.asks && given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some() {
                "The project changed after the user approved this, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        (plan.work)(c)
    })
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(english)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let read = |c: &Connection, ctx: &Ctx| {
        let ctx = Ctx { lang: lang.into(), ..ctx.clone() };
        let (_, plan) = plan(app, c, &ctx, args)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    app.read(read).map_err(english)
}
