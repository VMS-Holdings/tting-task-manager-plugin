//! What an assistant can do here: the methods of the screen, under the same conditions. Each kind of record has a tool that reads it
//! and one that changes it, and each action of those is one method.
mod cards;
mod check;
mod props;

use crate::app;
use crate::ptypes::KINDS;
use crate::store::{self, ASSISTANT, SIGNED};
use check::check;
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env, Table};

const OVERVIEW: &str = "quality_safety_overview";
const INSPECTIONS: &str = "quality_safety_inspections";
const CHECKLISTS: &str = "quality_safety_checklists";
const ACTIONS: &str = "quality_safety_actions";
const REGISTERS: &str = "quality_safety_registers";
const RISKS: &str = "quality_safety_risks";
const CONTROLS: &str = "quality_safety_controls";
const JOBS: &str = "quality_safety_jobs";
const MEETINGS: &str = "quality_safety_meetings";
const PERMITS: &str = "quality_safety_permits";
const PEOPLE: &str = "quality_safety_people";
const SETTINGS: &str = "quality_safety_settings";
const STOCK: &str = "quality_safety_stock";
pub const DATES: &str = "quality_safety_dates";
const EXPORT: &str = "quality_safety_export";

const EDIT_INSPECTION: &str = "quality_safety_edit_inspection";
const EDIT_CHECKLIST: &str = "quality_safety_edit_checklist";
const EDIT_ACTION: &str = "quality_safety_edit_action";
const EDIT_REGISTER: &str = "quality_safety_edit_register";
const EDIT_RISK: &str = "quality_safety_edit_risk";
const EDIT_CONTROL: &str = "quality_safety_edit_control";
const EDIT_JOB: &str = "quality_safety_edit_job";
const EDIT_MEETING: &str = "quality_safety_edit_meeting";
const EDIT_PERMIT: &str = "quality_safety_edit_permit";
const EDIT_PERSON: &str = "quality_safety_edit_person";
const EDIT_SETTINGS: &str = "quality_safety_edit_settings";
const SAMPLE: &str = "quality_safety_sample";

/// The kind of record each tool is about.
const KIND_OF: &[(&str, &str, &str)] = &[
    (INSPECTIONS, EDIT_INSPECTION, "inspection"), (CHECKLISTS, EDIT_CHECKLIST, "checklist"), (ACTIONS, EDIT_ACTION, "action"), (REGISTERS, EDIT_REGISTER, "register"),
    (RISKS, EDIT_RISK, "risk"), (CONTROLS, EDIT_CONTROL, "control"), (JOBS, EDIT_JOB, "job"), (MEETINGS, EDIT_MEETING, "meeting"), (PERMITS, EDIT_PERMIT, "permit"), (PEOPLE, EDIT_PERSON, "person"),
];

const fn read(name: &'static str, does: &'static str, props: fn() -> Value, covers: &'static [&'static str]) -> Tool {
    Tool { name, does, reads: true, props, need: &[], covers }
}

pub const TOOLS: &[Tool] = &[
    read(OVERVIEW, "The state of quality and safety at this site: pass rate, how many problems were dealt with, live permits, late actions, what needs a look now (the most urgent first), open inspections, today's jobs, and the names and ids of people, checklists and registers. Rows with `sample: true` are made-up examples.",
        props::overview, &["state", "today", "glance"]),
    read(INSPECTIONS, "Inspections, 50 at a time with `total` and `counts`. With `id` one in full: questions, answers, score, problems, actions made from them, and its history.", props::inspections, &["list", "get", "history"]),
    read(CHECKLISTS, "Checklists, the forms inspections are made from, and the ones that come with the plugin. With `id` one with its whole form.", props::checklists, &["ready", "ready.get"]),
    read(ACTIONS, "Corrective actions: who has to do what until when. With `id` one with its comments and history.", props::actions, &[]),
    read(REGISTERS, "Risk registers: what each is about, the highest level it accepts, and how many risks it has.", props::registers, &[]),
    read(RISKS, "Risks with their score before and after the controls. With `id` one in full: why it has its score, its controls, reviews, acceptance and history.", props::risks, &["packs"]),
    read(CONTROLS, "Controls, the measures that lower risks, and what their checks say. With `id` one with its checks, risks and history.", props::controls, &[]),
    read(JOBS, "Jobs and the stage each is at. With `id` one in full: what stands in its way (`blocks`), its check, analysis, permits, whose signature is missing, and its history.", props::jobs, &["job.lessons"]),
    read(MEETINGS, "Records of meetings before work. With `id` one with everyone who took part and whether they signed.", props::meetings, &[]),
    read(PERMITS, "Work permits. With `id` one in full: isolation points, locks, readings, overlaps, what stands in its way (`blocks`), and its history.", props::permits, &["permit.again"]),
    read(PEOPLE, "People named in the records, with their department.", props::people, &["staff"]),
    read(SETTINGS, "The settings: whose computer this is (`me`), the usual days of actions, when notices come, the kinds of permit with their checks, and the words of the risk table.", props::none, &[]),
    read(STOCK, "Items of the inventory plugin by name, for the answer to a question with `stock`. Empty without that plugin. `at`: these came earlier, at that moment.", props::stock, &["stock"]),
    Tool { need: &["from", "to"], ..read(DATES, "Days of this site from one moment until another, without samples: an open corrective action is due (action), a risk is due for review (review), the acceptance of a risk ends (acceptance). At most 500; `more`: there were more. No names of people.", props::dates, &[]) },
    Tool { need: &["what"], ..read(EXPORT, "Saves a report, a list, a permit tag or a photo as a file in the user's downloads.", props::export, &["export"]) },
];

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}

const fn ask(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

/// The first method of an action is the one it runs.
pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_INSPECTION,
        does: "Makes and fills in inspections. Answer only what the user told you; never guess a measurement. Signatures, new photos and the approval are given on the screen by the person who is there.",
        props: props::edit_inspection,
        acts: &[
            act("start", "begins an inspection from a checklist, by `checklist` or `key`.", &["checklist", "key", "control"], &["inspection.start"]),
            act("edit", "changes the first page.", &["id", "rev", "head"], &["inspection.edit"]),
            act("answer", "answers one question or writes its note.", &["id", "item", "answer"], &["inspection.answer"]),
            act("measure", "records a measured value, skips a sample with a reason, or corrects a reading.", &["id", "item", "sample", "value", "skip", "reading"], &["inspection.measure"]),
            act("pass_section", "goes on past a section that did not pass, with a reason.", &["id", "section", "why"], &["inspection.pass"]),
            act("finish", "finishes it, or asks for approval when the checklist wants one. Gives the problems nobody decided about.", &["id", "rev"], &["inspection.finish"]),
            act("decide", "for the problems found: makes actions, links open ones, or leaves them.", &["id", "make", "link", "leave"], &["inspection.decide"]),
            act("copy", "begins a new one with the same first page and answers.", &["id"], &["inspection.copy"]),
            act("archive", "hides inspections or brings them back.", &["ids", "on"], &["inspection.archive"]),
            act("save_summary", "puts a summary into the report.", &["id", "rev", "summary"], &["inspection.summary"]),
            ask("reopen", "opens a finished one again. An approval and its signature are lost.", &["id"], &["inspection.reopen"]),
            ask("send_back", "sends one that waits for approval back.", &["id", "why"], &["inspection.sendback"]),
            ask("delete", "deletes inspections for good. Their actions stay.", &["ids"], &["inspection.delete"]),
        ],
    },
    Edit {
        name: EDIT_CHECKLIST,
        does: "Makes and changes checklists, the forms inspections are made from. Inspections already begun keep the form they began with.",
        props: props::edit_checklist,
        acts: &[
            act("save", "makes a checklist, or with `id` replaces its title and whole form. Read the form first and send all of it.", &["id", "rev", "title", "form"], &["checklist.save"]),
            act("copy", "copies one of the user's checklists by `id`, or one that comes with the plugin by `key`.", &["id", "key"], &["checklist.copy"]),
            act("archive", "hides checklists or brings them back.", &["ids", "on"], &["checklist.archive"]),
            ask("delete", "deletes checklists for good. Inspections keep their form.", &["ids"], &["checklist.delete"]),
        ],
    },
    Edit {
        name: EDIT_ACTION,
        does: "Changes corrective actions. Some states need evidence: a note you can write, a photo only the screen can add.",
        props: props::edit_action,
        acts: &[
            act("save", "makes an action, or changes it with `id`.", &["id", "rev", "set"], &["action.save"]),
            act("move", "changes its state. A repeating one brings the next when it closes.", &["id", "rev", "to", "note"], &["action.move"]),
            act("bulk", "changes state, person or due date of many. Gives those that lack evidence.", &["ids", "to", "assignee", "due"], &["action.bulk"]),
            act("comment", "adds a comment.", &["id", "text"], &["action.comment"]),
            act("effect", "records whether a finished action helped.", &["id", "ok"], &["action.effect"]),
            act("archive", "hides finished actions or brings them back.", &["ids", "on"], &["action.archive"]),
            ask("delete", "deletes actions for good.", &["ids", "series"], &["action.delete"]),
        ],
    },
    Edit {
        name: EDIT_REGISTER,
        does: "Changes risk registers: the lists that risks are kept in, each with the level it accepts.",
        props: props::edit_register,
        acts: &[
            act("save", "makes a register, or changes it with `id`.", &["id", "rev", "set"], &["register.save"]),
            act("archive", "hides a register with its risks, or brings it back.", &["id", "on"], &["register.archive"]),
        ],
    },
    Edit {
        name: EDIT_RISK,
        does: "Changes risks. What is left of one follows from likelihood, severity and the checks of its controls; you cannot set it.",
        props: props::edit_risk,
        acts: &[
            act("save", "makes a risk, or changes it with `id`.", &["id", "rev", "set"], &["risk.save"]),
            act("add", "adds many risks as drafts.", &["register", "rows"], &["risk.add"]),
            act("move", "opens, closes, archives a risk or makes it a draft.", &["id", "rev", "to", "why"], &["risk.move"]),
            act("link_control", "links a control to the risk `id`, changes the link, or takes it away.", &["id", "control", "link", "off"], &["risk.link"]),
            act("review", "records that an open risk was reviewed today.", &["id", "rev", "result", "note"], &["risk.review"]),
            act("ask_acceptance", "writes down or asks for the acceptance of a risk over the limit.", &["id", "rev", "step", "why", "by", "until", "note"], &["risk.accept"]),
            ask("accept", "accepts a risk over the limit that was asked for.", &["id", "by", "until", "note"], &["risk.accept"]),
            ask("reject", "refuses the acceptance.", &["id", "note"], &["risk.accept"]),
            ask("withdraw", "ends an acceptance.", &["id", "note"], &["risk.accept"]),
            ask("delete", "deletes risks that are drafts for good.", &["ids"], &["risk.delete"]),
        ],
    },
    Edit {
        name: EDIT_CONTROL,
        does: "Changes controls, the measures that lower risks, and records their checks.",
        props: props::edit_control,
        acts: &[
            act("save", "makes a control, or changes it with `id`.", &["id", "rev", "set", "risk"], &["control.save"]),
            act("check", "records that a control was checked.", &["id", "result", "date", "by", "note"], &["control.check"]),
            ask("delete", "deletes controls for good. The risks they lowered are scored again.", &["ids"], &["control.delete"]),
        ],
    },
    Edit {
        name: EDIT_JOB,
        does: "Takes jobs from the check before work to the end. Workers and the supervisor sign on the screen; quality_safety_jobs tells who has not signed.",
        props: props::edit_job,
        acts: &[
            act("save", "makes a job, or changes it with `id`.", &["id", "rev", "set"], &["job.save"]),
            act("check", "records the check before work, for a new round when there was one.", &["id", "rev", "answers", "differs", "differs_note", "by"], &["job.check"]),
            act("plan", "writes the analysis: steps, what can go wrong, controls, permits and holds.", &["id", "rev", "steps"], &["job.plan"]),
            act("confirm", "records which controls of the analysis are really there.", &["id", "rev", "done"], &["job.confirm"]),
            ask("start", "starts a job when nothing is in the way.", &["id"], &["job.go"]),
            ask("release_hold", "lets work go past a hold.", &["id", "step", "by"], &["job.go"]),
            ask("finish", "ends a job.", &["id", "by", "lesson"], &["job.go"]),
            ask("cancel", "cancels a job. It cannot be taken up again.", &["id", "why"], &["job.go"]),
            ask("delete", "deletes jobs that have not begun or were cancelled for good.", &["ids"], &["job.delete"]),
        ],
    },
    Edit {
        name: EDIT_MEETING,
        does: "Changes the records of meetings before work. Everyone who took part signs on the screen.",
        props: props::edit_meeting,
        acts: &[
            act("save", "makes a record, or changes it with `id`.", &["id", "rev", "set", "finish"], &["meeting.save"]),
            ask("delete", "deletes records of meetings for good.", &["ids"], &["meeting.delete"]),
        ],
    },
    Edit {
        name: EDIT_PERMIT,
        does: "Changes work permits. Pausing is the safe side, so it happens at once. What lets people work or closes a permit shows a card with everything that is confirmed by it. Name the people the user named, never yourself.",
        props: props::edit_permit,
        acts: &[
            act("request", "asks for a permit, or changes a request with `id`.", &["id", "rev", "set"], &["permit.save"]),
            act("check_point", "records that an isolation point is off and safe.", &["id", "rev", "point", "method", "value", "by"], &["permit.point"]),
            act("lock", "puts a worker's lock on or takes it off.", &["id", "worker", "lock", "locked"], &["permit.lock"]),
            act("record_reading", "records a reading during work.", &["id", "ok", "value", "by"], &["permit.read"]),
            act("pause", "stops the work of one or more permits at once.", &["ids", "why"], &["permit.pause"]),
            act("return", "hands a permit back after work. Every worker's lock must be off.", &["id", "rev", "note"], &["permit.return"]),
            act("archive", "hides closed and cancelled permits or brings them back.", &["ids", "on"], &["permit.archive"]),
            ask("issue", "issues a requested permit. All check items, isolation points and overlaps are on the card.", &["id", "by"], &["permit.issue"]),
            ask("resume", "lets paused work go on after everything was checked again.", &["id", "by"], &["permit.resume"]),
            ask("extend", "gives a permit a later end. Only its first issuer can.", &["id", "by", "end"], &["permit.extend"]),
            ask("close", "closes a returned permit after its test.", &["id", "by", "passed", "note"], &["permit.close"]),
            ask("cancel", "cancels a request.", &["id", "why"], &["permit.cancel"]),
        ],
    },
    Edit {
        name: EDIT_PERSON,
        does: "Changes the list of people who can be named in the records.",
        props: props::edit_person,
        acts: &[act("save", "adds a person, or changes one with `id`.", &["id", "name", "dept", "hidden"], &["person.save"])],
    },
    Edit {
        name: EDIT_SETTINGS,
        does: "Changes the settings.",
        props: props::edit_settings,
        acts: &[act("save", "changes the settings that are sent. New kinds of permit apply to new requests.", &["set"], &["prefs.save"])],
    },
    Edit {
        name: SAMPLE,
        does: "Example data of a made-up shop to look around with.",
        props: props::none,
        acts: &[
            act("load", "adds the examples, when there are none.", &[], &["sample.load"]),
            ask("clear", "takes all examples away for good, also what was changed or added in them. The user's own records stay.", &[], &["sample.clear"]),
        ],
    },
];

const FILES: &str = "A person takes or picks the photo and draws the signature. This plugin cannot open files outside its own folder, so a tool has nothing to add.";
const LOOKS: &str = "It gives a picture to the screen. quality_safety_export with `photo` saves a photo; a signature is not shown to an assistant.";
const WRITES: &str = "It asks the model to write a draft for the screen. An assistant writes it by itself and saves it with the other tools.";

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("inspection.approve", SIGNED),
    ("job.sign", SIGNED),
    ("file.add", FILES),
    ("file.get", LOOKS),
    ("job.draftcheck", "It keeps the half-given answers of an open form. An assistant sends all of them at once with `check`."),
    ("sheet.read", "An assistant reads the user's file by itself and adds the rows with `add` of quality_safety_edit_risk."),
    ("sheet.check", "`add` of quality_safety_edit_risk checks the rows the same way."),
    ("ai.checklist", WRITES),
    ("ai.answers", WRITES),
    ("ai.actions", WRITES),
    ("ai.summary", WRITES),
    ("ai.risks", WRITES),
    ("ai.job", WRITES),
    ("ai.permit", WRITES),
    ("ai.meeting", WRITES),
    ("ai.columns", WRITES),
];

const READ_RECORDS: &[&str] = &[OVERVIEW, INSPECTIONS, CHECKLISTS, ACTIONS, REGISTERS, RISKS, CONTROLS, JOBS, MEETINGS, PERMITS, PEOPLE, DATES, EXPORT];
const READ_ONE: &[&str] = &[INSPECTIONS, CHECKLISTS, ACTIONS, REGISTERS, RISKS, CONTROLS, JOBS, MEETINGS, PERMITS, PEOPLE];
const CHANGE_RECORDS: &[&str] = &[EDIT_INSPECTION, EDIT_CHECKLIST, EDIT_ACTION, EDIT_REGISTER, EDIT_RISK, EDIT_CONTROL, EDIT_JOB, EDIT_MEETING, EDIT_PERMIT, EDIT_PERSON, SAMPLE];

pub const DATA: &[Table] = &[
    Table { name: "records", reads: READ_RECORDS, changes: CHANGE_RECORDS, why: "" },
    Table { name: "history", reads: READ_ONE, changes: CHANGE_RECORDS, why: "" },
    Table { name: "numbers", reads: READ_ONE, changes: CHANGE_RECORDS, why: "The last number of each kind. A new record takes the next one, and its number is the `no` of that record." },
    Table { name: "files", reads: &[EXPORT], changes: &[EDIT_INSPECTION, EDIT_ACTION, SAMPLE], why: "Photos and signatures. Deleting the record they belong to deletes them. A signature is not shown to an assistant." },
    Table { name: "settings", reads: &[SETTINGS, PEOPLE, STOCK], changes: &[EDIT_SETTINGS], why: "" },
    Table { name: "told", reads: &[], changes: &[], why: "Which notices were already shown, so that each comes once." },
];

// ---------- what comes back ----------

/// Plain English for the assistant, with the key the screen would show.
fn english(env: &Env, key: &str, vars: &Value) -> String {
    let plain = |v: &Value| v.as_str().map_or_else(|| v.to_string(), |t| if t.starts_with("hazard.") { env.texts.t("en", t, &[]) } else { t.to_string() });
    let vars: Vec<(&str, String)> = vars.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), plain(v))).collect();
    format!("{} [{key}]", env.texts.t("en", key, &vars))
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// An answer that changed nothing becomes an error, which also takes back whatever was written on the way.
fn settled(env: &Env, answer: Rpc) -> Rpc {
    let v = answer.map_err(|Fault(code, key)| Fault(code, if code == USER_ERROR && key.starts_with("error.") { format!("Nothing was changed. {}", english(env, &key, &json!({}))) } else { key }))?;
    if v["blocked"].is_array() {
        let mut why: Vec<String> = list(&v["blocked"]).map(|b| english(env, b["why"].as_str().unwrap_or_default(), &b["vars"])).collect();
        why.extend(list(&v["missing"]).map(|m| format!("question `{}` ({}): {}", s(m, "item"), s(m, "ask"), english(env, m["why"].as_str().unwrap_or_default(), &json!({})))));
        let undone = left_undone(env, &v);
        if !undone.is_empty() {
            why.push(undone);
        }
        if v["need"].is_array() {
            why.push(format!("evidence needed with this change: {}", v["need"]));
        }
        return Err(tell(format!("Nothing was changed. In the way: {}", why.join("; "))));
    }
    if v["conflict"].is_object() {
        return Err(tell(format!("Nothing was changed: the record was changed by someone else and is now at rev {}. Read it again.", v["conflict"]["rev"])));
    }
    Ok(v)
}

/// What was asked for and not done, with the reason.
fn left_undone(env: &Env, out: &Value) -> String {
    let no = |f: &Value| if f["gone"] == true { format!("id {} (there is no such record)", f["id"]) } else { s(f, "no") };
    let failed: Vec<String> = list(&out["failed"]).map(no).collect();
    let mut said = vec![];
    if !failed.is_empty() {
        said.push(format!("Not possible in their state, or not there: {}.", failed.join(", ")));
    }
    let skipped: Vec<String> = list(&out["skipped"]).map(|r| format!("`{}`: {}", s(r, "title"), english(env, r["why"].as_str().unwrap_or_default(), &json!({})))).collect();
    if !skipped.is_empty() {
        said.push(format!("Not added: {}.", skipped.join("; ")));
    }
    said.join(" ")
}

/// Without what only reading the record needs to give.
fn short(mut v: Value) -> Value {
    if let Some(r) = v.get_mut("record").and_then(Value::as_object_mut) {
        for key in ["form", "answers", "shown", "previous", "older", "sections", "visible", "measured", "draft", "rounds", "extra"] {
            r.remove(key);
        }
    }
    v
}

fn call(c: &Connection, env: &Env, method: &str, args: &Value) -> Rpc {
    settled(env, app::run(c, env, ASSISTANT, method, args))
}

fn labelled(r: &Value) -> String {
    [s(r, "no"), s(r, "title")].join(" ").trim().to_string()
}

// ---------- reading ----------

/// Arguments that ask for something else than the list, each with what may stand beside it.
const ALONE: &[(&str, &[&str])] = &[("id", &[]), ("key", &[]), ("ready", &[]), ("packs", &[]), ("lessons", &[]), ("again", &[]), ("staff", &["text"])];

fn closed(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn asked_for(tool: &Tool, args: &Value) -> Out<()> {
    check(args, &closed((tool.props)(), tool.need), "")?;
    if tool.name == EXPORT {
        return Ok(());
    }
    let given = || args.as_object().into_iter().flatten().filter(|(_, v)| **v != false).map(|(k, _)| k.as_str());
    for (key, beside) in ALONE.iter().filter(|(key, _)| given().any(|k| k == *key)) {
        if let Some(more) = given().find(|k| k != key && !beside.contains(k)) {
            return Err(tell(format!("Nothing was read. `{key}` stands alone, without `{more}`.")));
        }
    }
    Ok(())
}

/// The list of a kind as the screen asks for it, from the arguments of its tool.
fn query(kind: &str, args: &Value) -> Value {
    let mut f: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    let mut out = json!({ "kind": kind, "limit": 50 });
    for (from, to) in [("text", "q"), ("sort", "sort"), ("offset", "offset"), ("limit", "limit")] {
        if let Some(v) = f.remove(from) {
            out[to] = v;
        }
    }
    if f.remove("open") == Some(json!(true)) {
        f.insert("tile".into(), json!("open"));
    }
    if let (true, Some(status)) = (kind == "risk", f.remove("status")) {
        f.insert("tab".into(), status);
    }
    out["f"] = Value::Object(f);
    out
}

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    asked_for(tool, args)?;
    let env = app.env();
    let ask = |method: &str, args: Value| {
        let mut out = Value::Null;
        app.write(|c| {
            out = call(c, &env, method, &args)?;
            Ok(Value::Null)
        })
        .map(|_| out)
    };
    let rows = |out: Value| {
        let n = list(&out["rows"]).count();
        done(format!("{n} of {} rows.", out["total"].as_u64().unwrap_or(n as u64)), out)
    };
    match name {
        OVERVIEW => {
            let (mut out, state) = (ask("today", args.clone())?, ask("state", json!({}))?);
            for key in ["today", "me", "people", "checklists", "registers", "sample", "empty"] {
                out[key] = state[key].clone();
            }
            done(format!("{} things need a look now.", list(&out["todo"]).count()), out)
        }
        SETTINGS => {
            let state = ask("state", json!({}))?;
            let mut out = state["prefs"].clone();
            for key in ["types", "levels"] {
                out[key] = state[key].clone();
            }
            done("The settings.", out)
        }
        STOCK => rows(settled(&env, app.call("stock", &json!({ "q": s(args, "text") })))?),
        DATES => {
            let out = crate::others::dates(app, args)?;
            done(format!("{} days.", list(&out["dates"]).count()), out)
        }
        EXPORT => export(&ask, args),
        _ => {
            let kind = KIND_OF.iter().find(|k| k.0 == name).map(|k| k.2).unwrap_or_default();
            if !args["id"].is_null() {
                let one = json!({ "kind": kind, "id": args["id"] });
                let mut out = ask("get", one.clone())?;
                out["history"] = ask("history", one)?["rows"].clone();
                return done(labelled(&out), out);
            }
            if args["key"].is_string() {
                return done("A checklist that comes with the plugin.", ask("ready.get", args.clone())?);
            }
            if !args["again"].is_null() {
                return done("Nothing was saved. Change the time and send it with `request`.", ask("permit.again", json!({ "id": args["again"] }))?);
            }
            if args["lessons"].is_object() {
                return rows(ask("job.lessons", args["lessons"].clone())?);
            }
            for key in ["ready", "packs"] {
                if args[key] == true {
                    return rows(ask(key, json!({}))?);
                }
            }
            if args["staff"] == true {
                return rows(settled(&env, app.call("staff", &json!({ "q": s(args, "text") })))?);
            }
            let mut plain = args.clone();
            for key in ["ready", "packs", "staff"] {
                plain.as_object_mut().map(|o| o.remove(key));
            }
            rows(ask("list", query(kind, &plain))?)
        }
    }
}

fn export(ask: &impl Fn(&str, Value) -> Rpc, args: &Value) -> Rpc {
    let mut asked = args.clone();
    if args["what"] == "list" {
        let kind = args["kind"].as_str().ok_or_else(|| tell("Nothing was saved. A list needs `kind`."))?;
        let reads = KIND_OF.iter().find(|k| k.2 == kind).map(|k| k.0).unwrap_or_default();
        if let (Some(tool), true) = (TOOLS.iter().find(|t| t.name == reads), args["filter"].is_object()) {
            check(&args["filter"], &closed((tool.props)(), &[]), "filter")?;
        }
        asked = query(kind, &args["filter"]);
        (asked["what"], asked["as"]) = (json!("list"), json!("csv"));
    }
    let out = ask("export", asked)?;
    let file = s(&out, "file");
    Ok(json!({ "summary": format!("{} is saved in the downloads.", file.rsplit('/').next().unwrap_or_default()), "result": {}, "files": [file] }))
}

// ---------- changing ----------

const PERSON_KEYS: [&str; 8] = ["by", "assignee", "holder", "lead", "inspector", "owner", "me", "who"];

/// A person given only as a name is meant as `{name}`. One given by an id has to be there.
fn people(c: &Connection, v: &mut Value) -> Out<()> {
    let one = |p: &mut Value| -> Out<()> {
        if let Value::String(name) = p {
            *p = json!({ "name": name });
        }
        match p["id"].as_i64() {
            Some(id) if store::find(c, "person", id)?.is_none() => Err(tell(format!("Nothing was changed. There is no person {id}; {PEOPLE} gives the ids."))),
            None if p.is_object() && p["name"].is_null() => Err(tell("Nothing was changed. A person needs `id` or `name`.")),
            _ => Ok(()),
        }
    };
    match v {
        Value::Object(o) => {
            for (key, x) in o.iter_mut() {
                match x {
                    Value::Array(all) if key == "crew" && all.iter().all(|p| p["who"].is_null()) => all.iter_mut().try_for_each(one)?,
                    _ if PERSON_KEYS.contains(&key.as_str()) => one(x)?,
                    _ => people(c, x)?,
                }
            }
            Ok(())
        }
        Value::Array(all) => all.iter_mut().try_for_each(|x| people(c, x)),
        _ => Ok(()),
    }
}

/// Names in the arguments that the record does not have. The screen can never send one, so the methods only leave them out.
fn strangers(a: &Asked, env: &Env) -> Out<()> {
    let (args, set) = (a.args, &a.args["set"]);
    for (key, kind) in [("risks", "risk"), ("jobs", "job")] {
        for id in list(&set[key]).filter_map(Value::as_i64) {
            if store::find(a.db, kind, id)?.is_none() {
                return Err(tell(format!("Nothing was changed. There is no {kind} {id}.")));
            }
        }
    }
    let given = |v: &Value| v.as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect::<Vec<_>>();
    let (what, given, known): (&str, Vec<String>, Vec<String>) = match (a.tool, a.action) {
        (EDIT_JOB, "check") => ("answers", given(&args["answers"]), list(&cards::read(a, env, "job", &args["id"])?["controls"]).map(|c| s(c, "key")).collect()),
        (EDIT_JOB, "confirm") => {
            let job = cards::read(a, env, "job", &args["id"])?;
            let places = |t: &Value| (0..list(&t["controls"]).count()).map(|n| format!("{}:{n}", s(t, "id"))).collect::<Vec<_>>();
            ("done", given(&args["done"]), list(&job["steps"]).flat_map(places).collect())
        }
        (EDIT_PERMIT, "request") if set["extra"].is_object() => {
            let old = if args["id"].is_null() { Value::Null } else { cards::read(a, env, "permit", &args["id"])? };
            let kind = set["type"].as_str().or(old["type"].as_str()).unwrap_or(KINDS[0]);
            let form = if old["type"] == kind { old["form"].clone() } else { call(a.db, env, "state", &json!({}))?["types"][kind].clone() };
            ("set.extra", given(&set["extra"]), list(&form["extra"]).map(|x| s(x, "key")).collect())
        }
        _ => return Ok(()),
    };
    match given.iter().find(|k| !known.contains(k)) {
        Some(k) => Err(tell(format!("Nothing was changed. `{what}` has no `{k}`. It takes: {}.", known.join(", ")))),
        None => Ok(()),
    }
}

/// The arguments of the method from those of the action.
fn arguments(a: &Asked) -> Out<Value> {
    let mut out: Map<String, Value> = a.args.as_object().cloned().unwrap_or_default();
    out.remove("action");
    let mut rename = |from: &str, to: &str| {
        if let Some(v) = out.remove(from) {
            out.insert(to.into(), v);
        }
    };
    match (a.tool, a.action) {
        (EDIT_INSPECTION, "edit") => rename("head", "set"),
        (EDIT_INSPECTION, "answer") => rename("answer", "set"),
        (EDIT_INSPECTION, "decide") => rename("leave", "skip"),
        (EDIT_RISK, "link_control") => rename("link", "set"),
        (EDIT_PERMIT, "lock") => {
            rename("worker", "who");
            rename("locked", "on");
        }
        (EDIT_REGISTER, "save") => {
            if let Some(Value::Object(set)) = out.remove("set") {
                out.extend(set);
            }
        }
        _ => {}
    }
    let mut out = Value::Object(out);
    people(a.db, &mut out)?;
    Ok(out)
}

/// Every argument is one the action takes, of its kind, and what the action cannot do without is there.
fn fitting(a: &Asked, edit: &Edit, act: &Act) -> Out<()> {
    let all = (edit.props)();
    let mut props: Map<String, Value> = act.needs.iter().map(|k| (k.to_string(), all[*k].clone())).collect();
    props.insert("action".into(), json!({ "type": "string" }));
    let may_be_new = ["save", "request", "copy"].contains(&act.name) && a.tool != EDIT_INSPECTION;
    let need: Vec<&str> = act.needs.iter().copied().filter(|k| ["ids", "set", "passed"].contains(k) || *k == "id" && !may_be_new).collect();
    check(a.args, &closed(Value::Object(props), &need), "")?;
    if a.args["form"].is_object() { check(&a.args["form"], &props::form(), "form") } else { Ok(()) }
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let edit = EDITS.iter().find(|e| e.name == a.tool).ok_or_else(|| tell(format!("unknown tool: {}", a.tool)))?;
    let act = edit.acts.iter().find(|x| x.name == a.action).ok_or_else(|| tell(format!("unknown action: {}", a.action)))?;
    let env = a.app.env();
    fitting(a, edit, act)?;
    strangers(a, &env)?;
    let mut args = arguments(a)?;
    let method = act.covers[0];
    let work = |args: Value, env: Env| {
        move |c: &Connection| {
            let out = call(c, &env, method, &args)?;
            let left = left_undone(&env, &out);
            if out["n"] == 0 && !left.is_empty() {
                return Err(tell(format!("Nothing was changed. {left}")));
            }
            let said = if out["record"].is_object() { labelled(&out["record"]) } else { left };
            done(format!("Done. {said}").trim(), short(out))
        }
    };
    if !act.asks {
        return Ok(Plan::quiet(work(args, env)));
    }
    let kind = KIND_OF.iter().find(|k| k.1 == a.tool).map(|k| k.2).unwrap_or_default();
    let card = match (a.tool, a.action) {
        (SAMPLE, _) => cards::clear_sample(a)?,
        (_, "delete") => cards::delete(a, &env, kind, &args)?,
        _ => cards::decide(a, &env, kind, &mut args)?,
    };
    // Tried and taken back, so that nobody is asked about something that cannot be done.
    a.db.execute_batch("SAVEPOINT tried")?;
    let tried = call(a.db, &env, method, &args);
    a.db.execute_batch("ROLLBACK TO tried; RELEASE tried")?;
    let tried = tried?;
    if list(&tried["failed"]).next().is_some() {
        return Err(tell(format!("Nothing was changed. {}", left_undone(&env, &tried))));
    }
    if tried["n"] == 0 {
        return Err(tell("Nothing was changed: there is nothing to delete."));
    }
    let touches = (args.to_string(), card.touches);
    Ok(Plan::card(card.title, card.rows, &touches, work(args, env)))
}
