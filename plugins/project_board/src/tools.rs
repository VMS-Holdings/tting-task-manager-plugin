//! What an assistant can do here: the same data, actions and rules as the screen. What cannot be taken back, or changes many days at
//! once, shows a card first. The card and the work are one plan, made again when it runs: when the project is no longer as the card
//! showed it, nothing happens.
use crate::app::App;
use crate::board::{Board, Task, items};
use crate::ctx::{Ctx, day_of, iso, same, squeeze};
use crate::day::{self, Day};
use crate::draft::{self, Draft, Item};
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
const DRAFT: &str = "project_board_draft";
const SETTINGS: &str = "project_board_settings";
const EDIT_PROJECT: &str = "project_board_edit_project";
const EDIT_TASK: &str = "project_board_edit_task";
const EDIT_FIXES: &str = "project_board_edit_fixes";
const EDIT_DRAFT: &str = "project_board_edit_draft";
const EDIT_SETTINGS: &str = "project_board_edit_settings";
const SAMPLE: &str = "project_board_sample";
const UNDO: &str = "project_board_undo";
/// Tasks in one answer.
const MOST: usize = 100;
const ROWS: usize = edit::ROWS;
/// Titles named on a card.
const NAMED: usize = 5;
const WEEK: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

/// A tool that changes nothing.
struct Read {
    name: &'static str,
    does: &'static str,
    props: &'static [&'static str],
    need: &'static [&'static str],
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

/// A tool that changes one kind of thing, one of `acts` at a time.
struct Edit {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

struct Act {
    /// Empty when the tool does only this and takes no `action`.
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do.
    foretells: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], foretells: &[] };

const READS: &[Read] = &[
    Read {
        name: PROJECTS,
        does: "All projects with goal day, progress, late tasks and expected end. `last_seen` is the one the user looked at last, `can_undo` the one whose last change project_board_undo takes back.",
        props: &[],
        need: &[],
        covers: &["state", "brief"],
    },
    Read {
        name: STATUS,
        does: "How a project stands: progress, expected end against the goal day, what is late or in danger, the days everyone has left, and its stages, people and labels with their ids. `suggested_fixes` is what the screen suggests to bring it back to its goal day, when the user asked for that there. With `text`, a report to send to others.",
        props: &["project", "text"],
        need: &[],
        covers: &["state", "copy.status"],
    },
    Read {
        name: TASKS,
        does: "Finds tasks of a project, at most 100 at a time, with planned and expected days. Without filters, all that are not archived. What is empty, 0 or false is left out of a task.",
        props: &["project", "find", "stage", "person", "label", "due", "blocked", "archived", "offset"],
        need: &[],
        covers: &["state", "copy.table"],
    },
    Read {
        name: TASK,
        does: "One task with everything: description, checklist with ids, the tasks it waits for and the ones that wait for it.",
        props: &["task", "project"],
        need: &["task"],
        covers: &["state"],
    },
    Read {
        name: TRY,
        does: "Shows what changes to the schedule come to, without saving: the expected end before and after, the tasks whose days change and the days everyone has left. Use it to bring a late project back to its goal day: look at project_board_status and project_board_tasks first, begin with tasks that decide the end (`decides_end`), change as little as possible, do not cut checking and testing, and when it cannot be reached honestly, move the goal day. When a task gets shorter, the tasks right behind it move up by themselves; one with `days_apart` was put later on purpose and moves up only with a `start` change. `no_effect` tells which changes move nothing, and why. Then show the result to the user before `apply` of project_board_edit_fixes. Without `changes`, what sliding the days alone comes to.",
        props: &["project", "changes"],
        need: &[],
        covers: &["fix.count"],
    },
    Read {
        name: DRAFT,
        does: "The plan the user had made on the screen and has not started yet. There is one at most, and it is no project until it is started. A task is called by its `no`, and `before` holds the numbers of the tasks that must be finished first. The days are worked out from the working days and the order.",
        props: &[],
        need: &[],
        covers: &["state"],
    },
    Read { name: SETTINGS, does: "Today and the days of the week nobody works.", props: &[], need: &[], covers: &["state"] },
];

const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_PROJECT,
        does: "Makes, changes and deletes projects, with who and what belongs to them: people, labels and stages. Everything in one call is done, or nothing.",
        acts: &[
            Act {
                name: "create",
                does: "Makes a project, with a plan of tasks or empty. To plan a goal, do not pick dates: give each task the working days it takes and the tasks that must be finished before it, and the dates are worked out so that one person does one task at a time. Use everything the user listed, keep a task to 5 days or less when possible, link only what really has to wait, end with the task that reaches the goal, leave days to check and correct, match tasks to what people do and spread them. Do not make up costs, laws or names. The answer has the dates and how it fits the goal day.",
                may: &["name", "goal", "start", "due", "people", "plan"],
                covers: &["project.add"],
                ..ACT
            },
            Act {
                name: "update",
                does: "Changes the project, and adds or changes its people, labels and stages. One that is there already, by name, is changed, any other is added.",
                may: &["project", "name", "goal", "start", "due", "people", "labels", "stages"],
                covers: &["project.set", "person.add", "person.set", "label.add", "label.set", "stage.add", "stage.set", "stage.move"],
                ..ACT
            },
            Act {
                name: "remove_parts",
                does: "Removes people, labels or stages. Their tasks stay, without that person or label. The tasks of a stage go to `move_to`.",
                may: &["project", "remove_people", "remove_labels", "remove_stages", "move_to"],
                asks: true,
                covers: &["person.delete", "label.delete", "stage.delete"],
                ..ACT
            },
            Act { name: "delete", does: "Deletes a project with all of its tasks for good.", needs: &["project"], asks: true, covers: &["project.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_TASK,
        does: "Adds, changes, moves and deletes the tasks of a project, with their checklists. Everything in one call is done, or nothing.",
        acts: &[
            Act { name: "add", does: "Adds 1 to 50 tasks.", needs: &["tasks"], may: &["project"], covers: &["task.add"], ..ACT },
            Act {
                name: "update",
                does: "Changes 1 to 50 tasks: only the fields given. Later tasks that have not begun move behind when days now overlap; the answer lists every task that moved, with its old and new days.",
                needs: &["updates"],
                may: &["project"],
                covers: &["task.set", "check.add", "check.set", "check.move", "check.delete"],
                foretells: &["shift.preview"],
                ..ACT
            },
            Act { name: "move", does: "Moves tasks to a stage or to another place in it. The last stage means done, and `finish` moves them there.", needs: &["which"], may: &["project", "stage", "above", "finish"], covers: &["task.move"], ..ACT },
            Act { name: "archive", does: "Takes tasks off the board. They can be restored.", needs: &["which"], may: &["project"], covers: &["task.archive"], ..ACT },
            Act { name: "restore", does: "Puts archived tasks back on the board.", needs: &["which"], may: &["project"], covers: &["task.restore"], ..ACT },
            Act { name: "delete", does: "Deletes archived tasks for good.", needs: &["which"], may: &["project"], asks: true, covers: &["task.delete", "archive.empty"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_FIXES,
        does: "Brings the schedule of a project back to its goal day.",
        acts: &[
            Act {
                name: "apply",
                does: "Makes changes to bring the project back to its goal day, and puts every open task on the day it is expected. Without `changes` only the days slide. First see what they come to with project_board_try_fixes and show it to the user.",
                may: &["project", "changes"],
                asks: true,
                covers: &["fix.apply", "slide"],
                ..ACT
            },
            Act { name: "dismiss", does: "Puts away the `suggested_fixes` of project_board_status. The schedule stays as it is.", may: &["project"], covers: &["fix.close"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_DRAFT,
        does: "Changes the plan that has not been started yet, as project_board_draft shows it. To plan a goal in a conversation, use `create` of project_board_edit_project instead.",
        acts: &[
            Act { name: "update", does: "Changes its name and tasks. A task with a `no` is changed, only in the fields given, one without is added at the end. What waited for a removed task then waits for the ones before it.", may: &["name", "tasks", "remove"], covers: &["draft.save"], ..ACT },
            Act { name: "take_back", does: "Puts back the plan from before the last change the user had made by words on the screen.", covers: &["draft.back"], ..ACT },
            Act { name: "start", does: "Makes a project of it. The draft is gone then.", covers: &["draft.start"], ..ACT },
            Act { name: "discard", does: "Throws it away for good.", asks: true, covers: &["draft.discard"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_SETTINGS,
        does: "Changes what holds for all projects.",
        acts: &[Act { name: "set_rest_days", does: "Sets the days of the week nobody works. Saved dates stay.", needs: &["rest_days"], asks: true, covers: &["rest.set"], ..ACT }],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up project to look around with.",
        acts: &[
            Act { name: "load", does: "Adds it.", covers: &["sample.load"], ..ACT },
            Act { name: "clear", does: "Deletes it. The user's own projects stay.", asks: true, covers: &["sample.clear"], ..ACT },
        ],
    },
    Edit { name: UNDO, does: "Takes back the last change of a project or its tasks, with the days that moved along. Only one step, and not after a deletion.", acts: &[Act { covers: &["undo"], ..ACT }] },
];

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "A counter the screen asks for every two seconds to see whether something changed."),
    ("look", "Keeps which project and tab the screen is on. project_board_projects tells it as `last_seen`."),
    ("band.hide", "Folds the notice about late tasks on the screen until tomorrow. Nothing of the project changes, and project_board_status tells the same."),
    ("plan.start", "Has a model plan the goal typed on the screen. The assistant makes the plan itself and gives it to `create` of project_board_edit_project."),
    ("draft.revise", "Has a model change the draft the way the person writes on the screen. The assistant makes the change itself with project_board_edit_draft."),
    ("fix.start", "Has a model look for changes to a late schedule. The assistant looks for them itself with project_board_try_fixes."),
    ("plan.stop", "Stops the model the person set to work on the screen."),
    ("job.close", "Puts away the notice on the screen that a model gave no answer."),
];

/// One table of the storage. `why` says what a tool does not reach, and the reason.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: &[Table] = &[
    Table {
        name: "settings",
        reads: &[SETTINGS, DRAFT],
        changes: &[EDIT_SETTINGS, EDIT_DRAFT],
        why: "Besides the days off and the draft it holds what the plugin notes for itself: the project and tab the screen was on, the goal last typed there, the state of a running model and counters.",
    },
    Table { name: "projects", reads: &[PROJECTS, STATUS], changes: &[EDIT_PROJECT, EDIT_FIXES, EDIT_DRAFT, SAMPLE, UNDO], why: "" },
    Table { name: "people", reads: &[STATUS], changes: &[EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "labels", reads: &[STATUS], changes: &[EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "stages", reads: &[STATUS], changes: &[EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "tasks", reads: &[TASKS, TASK], changes: &[EDIT_TASK, EDIT_PROJECT, EDIT_FIXES, EDIT_DRAFT, SAMPLE, UNDO], why: "" },
    Table { name: "links", reads: &[TASKS, TASK], changes: &[EDIT_TASK, EDIT_PROJECT, EDIT_FIXES, EDIT_DRAFT, SAMPLE, UNDO], why: "" },
    Table { name: "checks", reads: &[TASK], changes: &[EDIT_TASK, EDIT_PROJECT, EDIT_DRAFT, SAMPLE, UNDO], why: "" },
    Table { name: "undo", reads: &[PROJECTS], changes: &[UNDO], why: "The project as it was before the last change. A tool tells whose it is and puts it back, as the button on the screen does." },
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
        Some("busy") => "A model the user set to work on the screen is changing this now. Try again when it is done.".into(),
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

/// The schema of one argument of a tool.
fn prop(tool: &str, k: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let day = |about: &str| json!({ "type": ["string", "null"], "description": format!("YYYY-MM-DD. {about}") });
    let one = |about: &str| json!({ "type": ["integer", "string"], "description": about });
    let one_or_none = |about: &str| json!({ "type": ["integer", "string", "null"], "description": about });
    let list = |items: Value, most: usize, about: &str| json!({ "type": "array", "items": items, "minItems": 1, "maxItems": most, "description": about });
    let any = json!({ "type": ["integer", "string"] });
    let texts = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "maxItems": edit::CHECKS, "description": about });
    let work_days = json!({ "type": "integer", "minimum": 1, "maximum": draft::DAYS, "description": "Working days it takes." });
    let before = json!({ "type": "array", "items": any, "maxItems": edit::BEFORES, "description": "Ids or titles of all tasks that must be finished before this one. In `tasks`, also titles of the same call. Replaces the ones it had." });
    let color = json!({ "type": "integer", "minimum": 0, "maximum": 7, "description": "0 gray, 1 red, 2 orange, 3 yellow, 4 green, 5 teal, 6 blue, 7 purple." });
    let shared = json!({
        "title": text("One thing to do, at most 120 characters."), "note": text("Description."), "stage": one("Id or name of a stage. The first one for a new task."),
        "person": one_or_none("Id or name of someone in the project. null for nobody."), "label": one_or_none("Id or name of a label. null for none."),
        "start": day("First day."), "due": day("Last day. A task with only `start` takes one day."), "before": before, "blocked": text("What it is held up by. Empty when nothing."),
    });
    match (tool, k) {
        (TASKS, "find") => text("Part of the title or the description."),
        (TASKS, "stage") => one("Id or name of a stage."),
        (TASKS, "person") => one_or_none("Id or name. null for tasks nobody has."),
        (TASKS, "label") => one_or_none("Id or name. null for tasks without one."),
        (TASKS, "due") => json!({ "type": "string", "enum": ["late", "week", "none"], "description": "`late`: open and past due. `week`: open and due from today to 7 days from now. `none`: without a due day." }),
        (EDIT_DRAFT, "tasks") => list(
            schema(
                json!({
                    "no": { "type": "integer", "minimum": 1, "description": "The task to change. Left out for a new one." }, "title": text("One thing to do, at most 120 characters. A new task needs one."), "label": text("The kind of work. Empty for none."),
                    "person": json!({ "type": ["string", "null"], "description": "A name from its `people`. null for nobody." }), "days": work_days,
                    "before": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "maxItems": edit::BEFORES, "description": "Numbers of all tasks that must be finished before this one. Replaces the ones it had." }, "steps": texts("The checklist. Replaces the one it had."),
                }),
                &[],
            ),
            edit::TASKS,
            "Tasks to change or add. No dates.",
        ),
        (EDIT_DRAFT, "remove") => list(json!({ "type": "integer" }), edit::TASKS, "Numbers of tasks to take out."),
        (_, "text") => json!({ "type": "boolean", "description": "true: also the report as text, in the language of the app." }),
        (_, "task") => one("Id or title of the task."),
        (_, "blocked") => json!({ "type": "boolean" }),
        (_, "archived") => json!({ "type": "boolean", "description": "true: the archived ones instead." }),
        (_, "offset") => json!({ "type": "integer", "minimum": 0, "description": "Where to go on, from `next_offset`." }),
        (_, "project") => one("Id or name of a project. The one the user looked at last when left out."),
        (_, "name") => text("Name of the project, at most 40 characters."),
        (_, "goal") => text("What the project is to reach."),
        (_, "start") => {
            json!({ "type": "string", "description": "YYYY-MM-DD. First day of the project. For a new one today when left out." })
        }
        (_, "due") => day("The goal day. null for none."),
        (_, "people") => list(schema(json!({ "name": text("Name."), "new_name": text("To rename. Only for `update`."), "role": text("What the person does.") }), &["name"]), edit::PEOPLE, "The team."),
        (_, "plan") => list(
            schema(
                json!({
                    "title": text("One thing to do."), "label": text("The kind of work. 3 to 6 different ones over the plan."), "days": work_days,
                    "before": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "maxItems": edit::BEFORES, "description": "Places in this list, from 1, of the tasks that must be finished first." },
                    "person": text("A name from `people`."), "steps": texts("A checklist."),
                }),
                &["title", "days"],
            ),
            edit::TASKS,
            "The tasks in order. No dates.",
        ),
        (_, "labels") => list(schema(json!({ "name": text("Name."), "new_name": text("To rename."), "color": color }), &["name"]), edit::LABELS, "Labels to add or change."),
        (_, "stages") => list(
            schema(json!({ "name": text("Name."), "new_name": text("To rename."), "after": one("Id or name of the stage a new one goes behind."), "shift": { "type": "integer", "enum": [-1, 1], "description": "One place to the left or right." }, "folded": { "type": "boolean", "description": "true: the board shows it as a narrow strip." } }), &["name"]),
            edit::STAGES,
            "Stages to add or change. The first and the last can only be renamed.",
        ),
        (_, "remove_people") => list(any, edit::PEOPLE, "Ids or names."),
        (_, "remove_labels") => list(any, edit::LABELS, "Ids or names."),
        (_, "remove_stages") => list(any, edit::STAGES, "Ids or names. Not the first and the last."),
        (_, "move_to") => one("Id or name of the stage that takes the tasks of the removed stages."),
        (_, "tasks") => {
            let mut props = shared;
            props["steps"] = texts("A checklist.");
            list(schema(props, &["title"]), ROWS, "Tasks to add.")
        }
        (_, "updates") => {
            let mut props = shared;
            props["task"] = one("Id or title of the task.");
            props["done_on"] = json!({ "type": "string", "description": "YYYY-MM-DD. The day it was done, for a task that is done." });
            for (key, about) in [("tick", "Steps that are done, by id or text."), ("untick", "Steps that are open again."), ("remove_steps", "Steps to take out.")] {
                props[key] = list(any.clone(), edit::CHECKS, about);
            }
            props["change_steps"] = list(
                schema(json!({ "step": one("Id or text of the step."), "text": text("The new text."), "shift": { "type": "integer", "enum": [-1, 1], "description": "One place up or down." } }), &["step"]),
                edit::CHECKS,
                "Steps to write anew or to move.",
            );
            props["add_steps"] = texts("Steps to add to the checklist.");
            list(schema(props, &["task"]), ROWS, "One entry for each task.")
        }
        (_, "which") => list(any, edit::TASKS, "Ids or titles of tasks."),
        (_, "stage") => one("Id or name of the stage to move to."),
        (_, "above") => one("Id or title of the task they go right above. The bottom when left out."),
        (_, "finish") => json!({ "type": "boolean", "description": "true: they are done." }),
        (_, "changes") => {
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
        (_, "rest_days") => {
            json!({ "type": "array", "items": { "type": "string", "enum": WEEK }, "maxItems": 6, "description": "All days nobody works. Empty when every day is a working day." })
        }
        _ => json!({ "type": "string" }),
    }
}

impl Read {
    fn schema(&self) -> Value {
        let props: Map<String, Value> = self.props.iter().map(|k| (k.to_string(), prop(self.name, k))).collect();
        schema(Value::Object(props), self.need)
    }

    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "annotations": { "readOnlyHint": true }, "inputSchema": self.schema(), "covers": self.covers })
    }
}

impl Edit {
    fn schema(&self, acts: &[&Act]) -> Value {
        let mut props: Map<String, Value> = acts.iter().flat_map(|a| a.needs.iter().chain(a.may)).map(|k| (k.to_string(), prop(self.name, k))).collect();
        let names: Vec<&str> = acts.iter().map(|a| a.name).filter(|n| !n.is_empty()).collect();
        if names.is_empty() {
            return schema(Value::Object(props), &[]);
        }
        props.insert("action".into(), json!({ "type": "string", "enum": names }));
        schema(Value::Object(props), &["action"])
    }

    /// Nothing when every action needs a card: outside the app there is none.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let join = |keys: &[&str]| keys.join("`, `");
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs `{}`.", join(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May have `{}`.", join(a.may)) };
            format!("\n- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let lines: String = acts.iter().filter(|a| !a.name.is_empty()).map(line).collect();
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let covers: Vec<&str> = acts.iter().flat_map(|a| a.covers.iter().chain(a.foretells)).copied().collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}{lines}", self.does), "inputSchema": self.schema(&acts), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    fn act(&self, args: &Value) -> Out<&'static Act> {
        let said = args["action"].as_str().unwrap_or_default();
        self.acts.iter().find(|a| a.name == said).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = READS.iter().map(Read::json).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| _ = t.remove("covers"));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

/// Some assistants send every argument there is, with null for those they do not mean. It stays only where the schema gives it a meaning.
fn meant(schema: &Value, v: &Value) -> Value {
    match v {
        Value::Object(o) => {
            let of = |k: &str| &schema["properties"][k];
            let kept = o.iter().filter(|(k, v)| !v.is_null() || items(&of(k)["type"]).any(|t| t == "null"));
            kept.map(|(k, v)| (k.clone(), meant(of(k), v))).collect::<Map<_, _>>().into()
        }
        Value::Array(a) => a.iter().map(|v| meant(&schema["items"], v)).collect(),
        other => other.clone(),
    }
}

fn meant_for(name: &str, args: &Value) -> Value {
    let tool = list(false).into_iter().find(|t| t["name"] == name).unwrap_or_default();
    meant(&tool["inputSchema"], args)
}

/// An argument the schema does not know. Left alone, the assistant would take it for done.
fn unknown<'a>(schema: &'a Value, v: &Value, within: Option<&'a str>) -> Option<(String, &'a Value, Option<&'a str>)> {
    match v {
        Value::Object(o) => o.iter().filter(|(_, v)| !v.is_null()).find_map(|(k, v)| match schema["properties"].as_object().and_then(|p| p.get_key_value(k)) {
            Some((k, s)) => unknown(s, v, Some(k)),
            None => Some((k.clone(), schema, within)),
        }),
        Value::Array(a) => a.iter().find_map(|v| unknown(&schema["items"], v, within)),
        _ => None,
    }
}

fn only_known(schema: &Value, args: &Value, of: &str) -> Out<()> {
    let Some((k, there, within)) = unknown(schema, args, None) else { return Ok(()) };
    let takes: Vec<&str> = there["properties"].as_object().into_iter().flatten().map(|(k, _)| k.as_str()).filter(|k| *k != "action").collect();
    let takes = if takes.is_empty() { "nothing".into() } else { format!("`{}`", takes.join("`, `")) };
    let (place, who) = within.map_or_else(|| (String::new(), "It".to_string()), |w| (format!(" in `{w}`"), format!("`{w}`")));
    Err(tell(format!("{of} does not know `{k}`{place}. {who} takes {takes}. Nothing was done.")))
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
    state::seen(c)?.ok_or_else(|| tell(format!("There is no project yet. Make one with `create` of {EDIT_PROJECT}.")))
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
    let all = state::brief(c, ctx)?;
    let undo = edit::last(c)?.map(|(_, project)| project);
    let row = |p: &Value| {
        json!({ "id": p["id"], "name": p["name"], "goal_day": p["due"], "percent": p["percent"], "done": p["done"], "tasks": p["total"], "late_tasks": p["late"], "expected_end": p["finish"],
            "days_late": p["gap"], "sample": p["sample"], "last_seen": p["id"] == all["seen"], "can_undo": p["id"].as_i64() == undo })
    };
    let rows: Vec<Value> = items(&all["projects"]).map(row).collect();
    let note = "`days_late`: working days the project ends after its goal day. Below zero: days to spare. null without a goal day, or when no open task has dates.";
    done(format!("{} projects.", rows.len()), json!({ "projects": rows, "note": note }))
}

/// What the screen suggests, in the form `changes` takes.
fn suggested(b: &Board, ctx: &Ctx) -> Value {
    let offer = fix::offer(b, &ctx.cal);
    if offer.is_null() {
        return offer;
    }
    let change = |v: &Value| {
        let c = Change::of(v)?;
        let mut out = json!({ "kind": c.kind(), "task": c.task() });
        match c {
            Change::Days(_, n) => out["days"] = json!(n),
            Change::Together(_, before) => out["before"] = json!(before),
            Change::Start(_, d) | Change::Due(d) => out["date"] = json!(day::write(d)),
            Change::Person(_, who) => out["person"] = json!(who),
            Change::Drop(_) => {}
        }
        Some(json!({ "change": lean(out), "text": v["text"], "why": v["why"] }))
    };
    json!({ "summary": offer["summary"], "out_of_date": offer["stale"], "changes": items(&b.offer["changes"]).filter_map(change).collect::<Vec<_>>(), "end_after": offer["all"]["now"], "days_late_after": offer["all"]["gap"] })
}

fn draft_told(c: &Connection, ctx: &Ctx) -> Out<Value> {
    let Some((d, was)) = draft::load(c)? else { return Ok(Value::Null) };
    let task = |(i, (start, due)): (&Item, (Day, Day))| json!({ "no": i.no, "title": i.title, "label": i.label, "person": i.person, "days": i.days, "before": i.before, "steps": i.checks, "start": day::write(start), "due": day::write(due) });
    Ok(json!({
        "name": d.name, "goal": d.goal, "start": day::write(d.start), "goal_day": iso(d.due), "end": iso(d.finish(ctx)), "days_late": d.gap(ctx),
        "people": d.people.iter().map(|(name, role)| json!({ "name": name, "role": role })).collect::<Vec<_>>(), "can_take_back": was.is_some(),
        "tasks": d.items.iter().zip(d.dates(ctx)).map(task).collect::<Vec<_>>(),
    }))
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
        "people": people, "labels": b.labels.iter().map(|l| json!({ "id": l.id, "name": l.name, "color": l.color })).collect::<Vec<_>>(),
        "stages": b.stages.iter().map(|s| json!({ "id": s.id, "name": s.name, "tasks": b.live().filter(|t| t.stage == Some(s.id)).count(), "folded": s.folded })).collect::<Vec<_>>(),
        "suggested_fixes": suggested(b, ctx),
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
    for one in items(&v["change_steps"]) {
        let id = pick(&one["step"], "step", &all)?;
        if !one["text"].is_null() {
            edit::set_check(b, id, &json!({ "text": one["text"] }))?;
        }
        if let Some(by) = one["shift"].as_i64() {
            edit::move_check(b, id, by)?;
        }
    }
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

/// Folding is no change to take back, so it is not in what `edit` compares.
fn fold(c: &Connection, b: &Board, args: &Value) -> Out<bool> {
    let mut any = false;
    for v in items(&args["stages"]) {
        let Some(folded) = v["folded"].as_bool() else { continue };
        let name = v["new_name"].as_str().or(v["name"].as_str()).unwrap_or_default();
        if let Some(s) = b.stages.iter().find(|s| same(&s.name, name)) {
            edit::fold(c, s.id, folded)?;
            any |= s.folded != folded;
        }
    }
    Ok(any)
}

/// The draft with only what was given changed.
fn redraft(d: &Draft, args: &Value) -> Out<Draft> {
    let mut rows: Vec<Value> = d.items.iter().map(Item::json).collect();
    let at = |rows: &[Value], no: &Value| rows.iter().position(|r| r["no"] == *no).ok_or_else(|| tell(format!("No task {no} in the draft. Read {DRAFT} for the numbers. Nothing was changed.")));
    for no in items(&args["remove"]) {
        let gone = at(&rows, no)?;
        rows.remove(gone);
    }
    for v in items(&args["tasks"]) {
        let place = if v["no"].is_null() {
            rows.push(json!({ "no": 0, "days": 1 }));
            rows.len() - 1
        } else {
            at(&rows, &v["no"])?
        };
        let wrong = |why: String| tell(format!("Task {}: {why}. Nothing was changed.", if v["no"].is_null() { format!("\"{}\"", s(v, "title")) } else { v["no"].to_string() }));
        for (from, to) in [("title", "title"), ("label", "label"), ("person", "person"), ("days", "days"), ("before", "before"), ("steps", "checks")] {
            if let Some(x) = v.get(from) {
                rows[place][to] = x.clone();
            }
        }
        if v.get("days").is_some_and(|n| !n.as_i64().is_some_and(|n| (1..=draft::DAYS).contains(&n))) {
            return Err(wrong(format!("`days` must be 1 to {}", draft::DAYS)));
        }
        let who = s(v, "person");
        if !who.is_empty() && d.who(&who).is_none() {
            return Err(wrong(format!("\"{who}\" is not one of its people")));
        }
        if let Some(no) = items(&v["before"]).find(|no| **no == v["no"] || !rows.iter().any(|r| r["no"] == **no)) {
            return Err(wrong(format!("`before` holds {no}, which is no other task of the draft")));
        }
    }
    d.save(&json!({ "name": args["name"], "tasks": rows }))
}

/// What an action would do now. The card is in the language of `ctx`.
fn plan<'a>(app: &'a App, c: &Connection, ctx: &'a Ctx, tool: &Edit, act: &Act, args: &'a Value) -> Out<Plan<'a>> {
    let name = if act.name.is_empty() { tool.name } else { act.name };
    let takes = tool.schema(&[act]);
    only_known(&takes, args, &format!("`{name}`"))?;
    if let Some(k) = act.needs.iter().find(|k| args[**k].is_null()) {
        return Err(tell(format!("`{name}` needs `{k}`.")));
    }
    let board = |first: Option<&Value>| Board::load(c, project_of(c, args, first)?);
    let which = |archived: bool| -> Out<(i64, Vec<i64>)> {
        let b = board(args["which"].get(0))?;
        Ok((b.id, tasks_in(&b, &args["which"], archived)?))
    };
    let drafted = || draft::load(c)?.map(|(d, _)| d).ok_or_else(|| tell("There is no draft. One is made on the screen of the plugin, and gone once it is started."));
    Ok(match (tool.name, act.name) {
        (EDIT_PROJECT, "create") => quiet(Box::new(move |c| create(c, ctx, args))),
        (EDIT_PROJECT, "update") => {
            let id = board(None)?.id;
            quiet(Box::new(move |c| {
                let did = edit::edit(c, ctx, id, true, |b, _| {
                    edit::set_project(b, args)?;
                    add_or_set(b, args)
                })?;
                let mut out = told("The project was changed.".into(), &did)?;
                if fold(c, &did.board, args)? {
                    out["summary"] = json!("The project was changed.");
                }
                Ok(out)
            }))
        }
        (EDIT_PROJECT, "remove_parts") => remove_plan(ctx, &board(None)?, args)?,
        (EDIT_PROJECT, _) => delete_project_plan(ctx, &board(None)?, "card.delete_project", None),
        (EDIT_TASK, "add") => {
            let b = board(None)?;
            let titles: Vec<String> = items(&args["tasks"]).map(|t| s(t, "title")).collect();
            let rows = items(&args["tasks"]).enumerate().map(|(i, v)| fields(&b, v, &titles, Some(i))).collect::<Out<Vec<Value>>>()?;
            quiet(Box::new(move |c| {
                let did = edit::edit(c, ctx, b.id, true, |b, acts| edit::add_tasks(b, &ctx.cal, &json!(rows), acts))?;
                told(format!("{} tasks were added.", did.ids.len()), &did)
            }))
        }
        (EDIT_TASK, "update") => {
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
        (EDIT_TASK, "move") => {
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
        (EDIT_TASK, "archive") => {
            let (id, ids) = which(false)?;
            quiet(Box::new(move |c| told(format!("{} tasks were archived.", ids.len()), &edit::edit(c, ctx, id, true, |b, _| edit::archive_tasks(b, &ctx.cal, &ids))?)))
        }
        (EDIT_TASK, "restore") => {
            let (id, ids) = which(true)?;
            quiet(Box::new(move |c| told(format!("{} tasks were restored.", ids.len()), &edit::edit(c, ctx, id, true, |b, _| edit::restore_tasks(b, &ids))?)))
        }
        (EDIT_TASK, _) => {
            let b = board(args["which"].get(0))?;
            let ids = tasks_in(&b, &args["which"], true).map_err(|e| tell(format!("{} Only archived tasks can be deleted: `archive` them first.", e.1)))?;
            let titles: Vec<String> = ids.iter().filter_map(|id| b.task(*id).ok()).map(|t| t.title.clone()).collect();
            let rows = vec![(ctx.say("card.project", &[]), b.name.clone()), (ctx.say("card.which", &[]), short(ctx, &titles))];
            let mark = stamp(&(b.id, b.rev, &ids));
            let work: Work = Box::new(move |c| {
                edit::edit(c, ctx, b.id, false, |b, _| edit::delete_tasks(b, &ids))?;
                done(format!("{} tasks were deleted.", ids.len()), json!({ "deleted": ids }))
            });
            Plan { title: ctx.say("card.delete_tasks", &[]), rows, stamp: mark, work }
        }
        (EDIT_FIXES, "apply") => fixes_plan(ctx, &board(items(&args["changes"]).find_map(|v| v.get("task").filter(|t| t.is_i64())))?, args)?,
        (EDIT_FIXES, _) => {
            let b = board(None)?;
            if b.offer.is_null() {
                return Err(tell(format!("Nothing is suggested for {}.", b.name)));
            }
            quiet(Box::new(move |c| {
                edit::edit(c, ctx, b.id, true, |b, _| {
                    b.offer = Value::Null;
                    Ok(())
                })?;
                done("The suggestion was put away. The schedule is as it was.", json!({ "project": { "id": b.id, "name": b.name } }))
            }))
        }
        (EDIT_DRAFT, "update") => {
            drafted()?;
            if act.may.iter().all(|k| args[*k].is_null()) {
                return Err(tell("Give `name`, `tasks` or `remove`."));
            }
            quiet(Box::new(move |c| {
                draft::change(c, |d| redraft(d, args))?;
                done("The draft was changed.", json!({ "draft": draft_told(c, ctx)? }))
            }))
        }
        (EDIT_DRAFT, "take_back") => {
            drafted()?;
            quiet(Box::new(move |c| {
                draft::back(c)?;
                done("The draft is as it was before the last change by words.", json!({ "draft": draft_told(c, ctx)? }))
            }))
        }
        (EDIT_DRAFT, "start") => {
            drafted()?;
            quiet(Box::new(move |c| {
                let b = draft::begin(c, ctx)?;
                done(format!("{} was made of the draft with {} tasks.", b.name, b.tasks.len()), json!({ "project": { "id": b.id, "name": b.name } }))
            }))
        }
        (EDIT_DRAFT, _) => {
            let d = drafted()?;
            let rows = vec![(ctx.say("card.project", &[]), d.name.clone()), (ctx.say("card.with", &[]), ctx.count("unit.tasks", d.items.len() as i64))];
            let work: Work = Box::new(|c| {
                draft::throw(c)?;
                done("The draft was thrown away.", json!({}))
            });
            Plan { title: ctx.say("card.discard_draft", &[]), rows, stamp: stamp(&d.json().to_string()), work }
        }
        (EDIT_SETTINGS, _) => {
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
        (SAMPLE, "load") => quiet(Box::new(move |c| {
            let id = sample::load(c, ctx)?;
            state::look(c, Some(id), Some("timeline"))?;
            done("The sample was added. It is made up.", json!({ "project": id }))
        })),
        (UNDO, _) => quiet(Box::new(|c| {
            let did = edit::undo(c, None)?;
            done(format!("The last change of {} was undone.", did.board.name), lean(json!({ "project": { "id": did.board.id, "name": did.board.name }, "moved": did.moved.iter().map(Moved::json).collect::<Vec<_>>() })))
        })),
        _ => {
            let id = sample::find(c)?.ok_or_else(|| tell("There is no sample to remove."))?;
            let more = (ctx.say("card.touched", &[]), ctx.count("unit.tasks", sample::touched(c)?));
            delete_project_plan(ctx, &Board::load(c, id)?, "card.clear_sample", Some(more))
        }
    })
}

fn editing(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let read = |work: &dyn Fn(&Board, &Ctx) -> Rpc, first: Option<&Value>| app.read(|c, ctx| work(&Board::load(c, project_of(c, args, first)?)?, ctx));
    if let Some(tool) = READS.iter().find(|t| t.name == name) {
        only_known(&tool.schema(), args, name)?;
    }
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
        DRAFT => {
            let draft = app.read(draft_told)?;
            let said = draft["name"].as_str().map_or_else(|| "There is no draft.".into(), |name| format!("{name}: {} tasks, not started.", items(&draft["tasks"]).count()));
            return done(said, json!({ "draft": draft }));
        }
        SETTINGS => {
            let off = app.read(|_, ctx| Ok(ctx.cal.off.0.clone()))?;
            let names: Vec<&str> = off.iter().map(|d| WEEK[*d as usize]).collect();
            return done(format!("Nobody works on: {}.", if names.is_empty() { "no day".into() } else { names.join(", ") }), json!({ "today": day::write(day::today()), "rest_days": names }));
        }
        _ => {}
    }
    let tool = editing(name)?;
    app.write(|c| {
        let (ctx, act) = (app.ctx(c)?, tool.act(args)?);
        let plan = plan(app, c, &ctx, tool, act, args)?;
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
    run(app, name, &meant_for(name, args), stamp, outside).map_err(english)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let (tool, args) = (editing(name)?, &meant_for(name, args));
    let read = |c: &Connection, ctx: &Ctx| {
        let ctx = Ctx { lang: lang.into(), ..ctx.clone() };
        let plan = plan(app, c, &ctx, tool, tool.act(args)?, args)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    app.read(read).map_err(english)
}
