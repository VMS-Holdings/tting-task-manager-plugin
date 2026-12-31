//! What an assistant can do here: the methods of the screen, under the same conditions. Each action of an edit is one method.
use crate::app;
use crate::export::{day_time, name};
use crate::store::{self, ASSISTANT, SIGNED};
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env};

// ---------- arguments ----------

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn object(about: &str) -> Value {
    json!({ "type": "object", "description": about })
}

fn many(of: &str, about: &str) -> Value {
    json!({ "type": "array", "items": { "type": of }, "description": about })
}

fn choice(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn id() -> Value {
    whole("The `id` of the record, not its number such as AC-0001.")
}

fn ids() -> Value {
    many("integer", "The `id` of each record.")
}

fn rev() -> Value {
    whole("Optional: the `rev` you read. When the record has changed since, nothing is saved and you are told.")
}

fn on() -> Value {
    flag("true archives, false restores. True without it.")
}

/// Ends the description of every tool that names people.
macro_rules! with_people {
    ($does:literal) => {
        concat!($does, " A person is {\"id\"} of the list of people, or {\"name\"}; a name that is not in the list becomes a new person, so look it up first.")
    };
}

const FORM: &str = "{description, approval: bool, cover: [Item], pages: [{id, title, sections: [{id, title, gate: bool, items: [Item]}]}]}. gate: the next section stays locked until this one passes. \
Item: {id, ask, type: choice|multi|check|text|number|slider|date|signature|photo|measure, must: bool, help, options: [{id, text, score, color: green|red|blue|yellow|gray, flag: bool, na: bool}] (2 to 10, for choice and multi), \
range: {min, max, step} (slider), spec: {unit, target, low, high, min, max} (measure; min and max are the critical limits), samples: 1 to 50, stock: bool, rules: [{when: {op: is|over|under|between, options: [option id], a, b}, need: {note, photo, action: bool}, items: [Item]}]}. \
ids are short texts such as p1, s1, i1, each once in a checklist. flag: this answer is a problem. At most 200 items.";

fn props_find() -> Value {
    json!({
        "kind": choice(&["inspection", "checklist", "action", "risk", "register", "control", "job", "meeting", "permit", "person", "ready", "packs", "staff", "stock", "lessons"],
            "What to look for. ready: checklists that come with the plugin. packs: risks by trade. staff: people of the HR records plugin. stock: items of the inventory plugin. lessons: what earlier jobs left for a job with this `title`, `place` and `hazards`."),
        "q": text("Words that must all be in the row."),
        "f": object("Filters. inspection: status open|approval|done, checklist, place, inspector, approver, from, to. action: tile open|late|week, status todo|doing|done|cannot, type, priority, assignee, place, label, due late|today|week|none, source {kind, id}. \
risk: register, tab all|draft|open|closed|archived, category, place, over, bare (no controls), noaction, review (bools). control: health good|watch|failed|unknown, type, state. job: status, from, to. permit: tile working|asked|soon|close, type, zone, status. \
All: archived: true for the archived ones. People, checklists and registers by id, days as YYYY-MM-DD."),
        "sort": text("inspection: updated, title, score, started, finished. action: due, priority, created. risk: left, title, next_review. permit: new, soon, type. checklist: updated, title."),
        "offset": whole("Rows to skip."),
        "limit": whole("At most this many rows, 50 without it, 200 at most."),
        "title": text("For lessons."), "place": text("For lessons."), "hazards": many("string", "For lessons: high, hot, confined, isolation, dig, live.")
    })
}

fn props_get() -> Value {
    json!({ "kind": choice(&["inspection", "checklist", "action", "risk", "register", "control", "job", "meeting", "permit", "person", "ready", "again"], "ready: the form of a checklist that comes with the plugin, by `key`. again: the `permit` to ask for the same permit once more, by the `id` of the old one. Nothing is saved."),
        "id": id(), "key": text("For ready: its key.") })
}

fn props_export() -> Value {
    json!({ "what": choice(&["inspection", "meeting", "job", "permit", "tag", "list", "form"], "A report of one record, the tag of a permit to hang at the place of work, a list, or the empty form for importing risks."),
        "id": id(), "kind": choice(&["inspection", "checklist", "action", "risk", "control", "job", "meeting", "permit", "person"], "For a list."),
        "f": object("For a list: the filters of quality_safety_find."), "q": text("For a list: words to find."), "sort": text("For a list."),
        "as": choice(&["pdf", "docx", "csv", "xlsx"], "inspection: pdf, docx or csv. meeting, job, permit: pdf or docx. tag: pdf. list: csv. form: xlsx or csv.") })
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "quality_safety_overview",
        does: "The state of quality and safety at this site: pass rate, how many problems were dealt with, live permits, late actions, what needs a look now (the most urgent first), open inspections and today's jobs. Rows with `sample: true` are made-up examples.",
        reads: true,
        props: || json!({ "days": { "type": "integer", "enum": [7, 30, 90], "description": "The period of the two rates, 30 without it." } }),
        need: &[],
        covers: &["state", "rev", "today"],
    },
    Tool {
        name: "quality_safety_find",
        does: "Lists and searches inspections, checklists, corrective actions, risks, controls, jobs, meetings, work permits and people. Gives 50 rows at a time with `total` and `counts`.",
        reads: true,
        props: props_find,
        need: &["kind"],
        covers: &["list", "ready", "packs", "staff", "stock", "job.lessons"],
    },
    Tool {
        name: "quality_safety_get",
        does: "Everything about one record with its history: questions and answers of an inspection, why a risk has its score, what stands in the way of a permit or a job, and whose signature is missing.",
        reads: true,
        props: props_get,
        need: &["kind"],
        covers: &["get", "history", "ready.get", "permit.again"],
    },
    Tool {
        name: "quality_safety_export",
        does: "Saves a report, a list or a permit tag as a file in the user's downloads.",
        reads: true,
        props: props_export,
        need: &["what"],
        covers: &["export"],
    },
];

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}

const fn ask(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: "quality_safety_checklist",
        does: "Makes and changes checklists, the forms inspections are made from. Inspections already begun keep the form they began with.",
        props: || json!({ "id": id(), "rev": rev(), "ids": ids(), "on": on(), "title": text("Name of the checklist."), "form": object(FORM), "key": text("Key of a checklist that comes with the plugin, from find with kind ready.") }),
        acts: &[
            act("save", "makes a checklist, or with `id` replaces its title and whole form. Read the form first and send all of it.", &["id", "rev", "title", "form"], &["checklist.save"]),
            act("copy", "copies one of the user's checklists by `id`, or one that comes with the plugin by `key`.", &["id", "key"], &["checklist.copy"]),
            act("archive", "hides checklists or brings them back.", &["ids", "on"], &["checklist.archive"]),
        ],
    },
    Edit {
        name: "quality_safety_inspection",
        does: with_people!("Makes and fills in inspections. Answer only what the user told you; never guess a measurement. Signatures and photos are added on the screen by the person who is there."),
        props: || {
            json!({
                "id": id(), "rev": rev(), "ids": ids(), "on": on(), "checklist": whole("Id of the checklist."), "key": text("Instead of `checklist`: key of one that comes with the plugin."), "control": whole("Optional: id of the control this inspection checks."),
                "head": object("Only the fields to change: {title, at: \"YYYY-MM-DDTHH:MM\", inspector: Person, place, doc_no, note}."),
                "item": text("Id of the question, from the form in `get`."),
                "answer": object("Only the fields to change: {value, note, seen: true (the guidance was read)}. value: option id for choice, [option id] for multi, true for check, a number, a text, \"YYYY-MM-DDTHH:MM\" for date, null to take the answer back."),
                "sample": whole("Which sample was measured, from 1."), "value": json!({ "type": "number", "description": "The measured value in the unit of the question." }),
                "skip": text("Instead of `value`: why this sample is skipped."), "reading": text("Id of a reading to correct, within 15 minutes."),
                "section": text("Id of the section."), "why": text("The reason."),
                "make": many("object", "Actions to make: {item, title, description, type: corrective|nonconformity|work|maintenance|repair|risk, priority: none|low|medium|high, assignee: Person, due: YYYY-MM-DD}."),
                "link": many("object", "Problems an open action already deals with: {item, action: its id}."), "leave": many("string", "Ids of questions whose problem needs no action."),
                "summary": object("{bad, todo, next}: what did not conform, what has to be done, what would go better next time. At most 3 lines each. Null takes it out.")
            })
        },
        acts: &[
            act("start", "begins an inspection from a checklist.", &["checklist", "key", "control"], &["inspection.start"]),
            act("edit", "changes the first page.", &["id", "rev", "head"], &["inspection.edit"]),
            act("answer", "answers one question or writes its note.", &["id", "item", "answer"], &["inspection.answer"]),
            act("measure", "records a measured value, skips a sample with a reason, or corrects a reading.", &["id", "item", "sample", "value", "skip", "reading"], &["inspection.measure"]),
            act("pass_section", "goes on past a section that did not pass, with a reason.", &["id", "section", "why"], &["inspection.pass"]),
            act("finish", "finishes it, or asks for approval when the checklist wants one. Gives the problems nobody decided about.", &["id", "rev"], &["inspection.finish"]),
            act("decide", "for the problems found: makes actions, links open ones, or leaves them.", &["id", "make", "link", "leave"], &["inspection.decide"]),
            act("reopen", "opens a finished one again. An approval is lost.", &["id", "rev"], &["inspection.reopen"]),
            act("copy", "begins a new one with the same first page and answers.", &["id"], &["inspection.copy"]),
            act("archive", "hides inspections or brings them back.", &["ids", "on"], &["inspection.archive"]),
            act("save_summary", "puts a summary into the report.", &["id", "rev", "summary"], &["inspection.summary"]),
        ],
    },
    Edit {
        name: "quality_safety_risk",
        does: with_people!("Risk registers, risks and the controls that lower them. Scores follow from likelihood, severity and the controls; you cannot set them. Accepting a risk is in quality_safety_authorize."),
        props: || {
            json!({
                "id": id(), "rev": rev(), "on": on(),
                "register": object("{title, scope, accept: the highest level that is accepted, 1 low to 4 very high, cycle: months between reviews, 0|1|3|6|12}."),
                "register_id": whole("Id of the register, the first one without it."),
                "risk": object("Only the fields to change: {register: id, title, hazard, description, category, place, owner: Person, likelihood: 1 to 5, severity: 1 to 5, target: {likelihood, severity}, cycle: 0|1|3|6|12 months}."),
                "rows": many("object", "At most 500 risks: {title, hazard, description, category, place, likelihood, severity, controls: [{name, type: remove|replace|isolate|engineer|admin|ppe}]}. They come in as drafts; the same title at the same place is skipped, and so is a row whose likelihood or severity is neither empty nor a whole number from 1 to 5; `skipped` says why."),
                "to": choice(&["open", "closed", "archived", "draft"], "open needs likelihood and severity, closed needs `why`."), "why": text("The reason."),
                "control": object("Only the fields to change: {title, description, owner: Person, type: remove|replace|isolate|engineer|admin|ppe, state: planned|active|stopped, verify: direct|checklist|document|none, checklist: id, every: days between checks, 0 for none, evidence: low|mid|high, pass: percent, part: percent}."),
                "risk_id": whole("Optional: id of a risk to link the control to."), "control_id": whole("Id of the control."),
                "link": object("{side: prevent|limit, key: bool, weight: low|mid|high}."), "off": flag("true takes the link away."),
                "result": choice(&["pass", "part", "fail", "same", "changed", "raised"], "check_control: pass, part or fail. review: same, changed or raised."),
                "date": text("The day of the check, YYYY-MM-DD, not in the future. Today without it."), "by": object("The person who checked, or who should approve."), "note": text("Note."),
                "step": choice(&["draft", "ask"], "draft keeps it, ask asks for the acceptance."), "until": text("The last day of the acceptance, YYYY-MM-DD, from tomorrow.")
            })
        },
        acts: &[
            act("save_register", "makes a register, or changes it with `id`.", &["id", "rev", "register"], &["register.save"]),
            act("archive_register", "hides a register or brings it back.", &["id", "on"], &["register.archive"]),
            act("save_risk", "makes a risk, or changes it with `id`.", &["id", "rev", "risk"], &["risk.save"]),
            act("add_risks", "adds many risks as drafts.", &["register_id", "rows"], &["risk.add"]),
            act("move_risk", "opens, closes, archives a risk or makes it a draft.", &["id", "rev", "to", "why"], &["risk.move"]),
            act("save_control", "makes a control, or changes it with `id`.", &["id", "rev", "control", "risk_id"], &["control.save"]),
            act("link_control", "links a control to the risk `id`, changes the link, or takes it away.", &["id", "control_id", "link", "off"], &["risk.link"]),
            act("check_control", "records that a control was checked.", &["id", "result", "date", "by", "note"], &["control.check"]),
            act("review", "records that an open risk was reviewed today.", &["id", "rev", "result", "note"], &["risk.review"]),
            act("ask_acceptance", "writes down or asks for the acceptance of a risk over the limit.", &["id", "rev", "step", "why", "by", "until", "note"], &["risk.accept"]),
        ],
    },
    Edit {
        name: "quality_safety_job",
        does: with_people!("Jobs from the check before work to the end, and meetings before work. Workers and the supervisor sign on the screen; `get` tells who has not signed. Starting and finishing are in quality_safety_authorize."),
        props: || {
            json!({
                "id": id(), "rev": rev(),
                "job": object("Only the fields to change: {title, place, equipment, lead: Person, crew: [Person], hazards: [high|hot|confined|isolation|dig|live], risks: [id], day: YYYY-MM-DD}."),
                "answers": object("{<key of the control>: true when it is in place, false when not}. Every control of `controls` in `get` needs an answer the user gave."),
                "differs": flag("Is anything different today?"), "differs_note": text("What is different. Needed when `differs` is true."), "by": object("Who checked."),
                "steps": many("object", "All steps in order: {id (of a step that stays), title, hazard, controls: [text], permits: [high|hot|confined|isolation|dig|live], hold: bool}. A change takes away the signatures."),
                "done": object("{\"<step id>:<place of the control in the step, from 0>\": true|false}, as confirmed at the place of work."),
                "why": text("The reason."),
                "meeting": object("Only the fields to change: {lead: Person, team, at: \"YYYY-MM-DDTHH:MM\", topic, notes, agenda: [{key: past|new|general, answer: yes|no|na, note}], crew: [{who: Person}], jobs: [id]}."),
                "finish": flag("true ends the meeting. Everyone in `crew` must have signed on the screen.")
            })
        },
        acts: &[
            act("save", "makes a job, or changes it with `id`.", &["id", "rev", "job"], &["job.save"]),
            act("check", "records the check before work, for a new round when there was one.", &["id", "rev", "answers", "differs", "differs_note", "by"], &["job.check"]),
            act("plan", "writes the analysis: steps, what can go wrong, controls, permits and holds.", &["id", "rev", "steps"], &["job.plan"]),
            act("confirm", "records which controls of the analysis are really there.", &["id", "rev", "done"], &["job.confirm"]),
            act("cancel", "cancels a job.", &["id", "rev", "why"], &["job.go"]),
            act("save_meeting", "makes the record of a meeting before work, or changes it with `id`.", &["id", "rev", "meeting", "finish"], &["meeting.save"]),
        ],
    },
    Edit {
        name: "quality_safety_permit",
        does: with_people!("Work permits before and during work. Pausing is the safe side, so it happens at once. Issuing, resuming, extending, closing and cancelling are in quality_safety_authorize."),
        props: || {
            json!({
                "id": id(), "rev": rev(), "ids": ids(), "on": on(),
                "permit": object("Only the fields to change: {type: isolation|confined|hot|high|dig|live, title, description, zone, place, equipment, start: \"YYYY-MM-DDTHH:MM\", end: \"HH:MM\" (the next day when not after the start), holder: Person, crew: [Person], \
points: [{id (of a point that stays), name, place, energy: electric|valve|stored|machine}], extra: {<key>: text}, notes, job: id, risks: [id]}. The keys of `extra` and the longest time are in `types` of quality_safety_overview."),
                "point": text("Id of the isolation point."), "method": choice(&["dead", "tag", "pin", "vent"], "dead: proved dead. tag: locked and tagged. pin: pinned. vent: pressure let out."),
                "value": text("The measured value, such as 0 V or O2 20.8%."), "by": object("The person who checked or measured."),
                "worker": whole("Id of the worker in `crew`."), "lock": text("Number of the lock."), "locked": flag("true puts the lock on, false takes it off."),
                "ok": flag("Did the reading pass? A failed one pauses the permit."), "why": text("The reason."), "note": text("How the place of work was left.")
            })
        },
        acts: &[
            act("request", "asks for a permit, or changes a request with `id`.", &["id", "rev", "permit"], &["permit.save"]),
            act("check_point", "records that an isolation point is off and safe.", &["id", "rev", "point", "method", "value", "by"], &["permit.point"]),
            act("lock", "puts a worker's lock on or takes it off.", &["id", "worker", "lock", "locked"], &["permit.lock"]),
            act("record_reading", "records a reading during work.", &["id", "ok", "value", "by"], &["permit.read"]),
            act("pause", "stops the work of one or more permits at once.", &["ids", "why"], &["permit.pause"]),
            act("return", "hands a permit back after work. Every worker's lock must be off.", &["id", "rev", "note"], &["permit.return"]),
            act("archive", "hides closed and cancelled permits or brings them back.", &["ids", "on"], &["permit.archive"]),
        ],
    },
    Edit {
        name: "quality_safety_action",
        does: with_people!("Corrective actions. Some states need evidence: a note you can write, a photo only the screen can add."),
        props: || {
            json!({
                "id": id(), "rev": rev(), "ids": many("integer", "The `id` of each action, at most 100."), "on": on(),
                "item": object("Only the fields to change: {title, description, type: corrective|nonconformity|work|maintenance|repair|risk, priority: none|low|medium|high, due: YYYY-MM-DD or null, time: HH:MM, assignee: Person, place, labels: [text], repeat: null|day|week|month|year (needs due), \
need: {doing, done, cannot: [note|photo]}, source: {kind: inspection|risk|job|permit|action, id, item}}. Without `due` a new one gets the usual days of its priority."),
                "to": choice(&["todo", "doing", "done", "cannot"], "The new state."), "note": text("Evidence for this change of state."),
                "assignee": object("The person."), "due": text("YYYY-MM-DD."), "text": text("The comment."), "ok": flag("Did it help?")
            })
        },
        acts: &[
            act("save", "makes an action, or changes it with `id`.", &["id", "rev", "item"], &["action.save"]),
            act("move", "changes its state. A repeating one brings the next when it closes.", &["id", "rev", "to", "note"], &["action.move"]),
            act("bulk", "changes state, person or due date of many. Gives those that lack evidence.", &["ids", "to", "assignee", "due"], &["action.bulk"]),
            act("comment", "adds a comment.", &["id", "text"], &["action.comment"]),
            act("effect", "records whether a finished action helped.", &["id", "ok"], &["action.effect"]),
            act("archive", "hides finished actions or brings them back.", &["ids", "on"], &["action.archive"]),
        ],
    },
    Edit {
        name: "quality_safety_authorize",
        does: with_people!("Decisions that let people work or close something. The user sees a card with everything that is confirmed by it: check items, overlaps, people. Name the people the user named, never yourself."),
        props: || {
            json!({
                "id": id(), "by": object("The person who decides: the issuer of a permit, who approves a risk, who checked a hold."), "end": text("The new end, \"YYYY-MM-DDTHH:MM\"."),
                "passed": flag("Did the closing test pass? With false only the test is kept and the permit stays open."), "note": text("What was seen in the closing test, or a note."),
                "why": text("The reason."), "until": text("Optional: the last day of the acceptance, YYYY-MM-DD, when it differs from the one asked for."), "step": text("Id of the step with the hold."), "lesson": text("Optional: what the next workers should know.")
            })
        },
        acts: &[
            ask("issue_permit", "issues a requested permit. All check items, isolation points and overlaps are on the card.", &["id", "by"], &["permit.issue"]),
            ask("resume_permit", "lets paused work go on after everything was checked again.", &["id", "by"], &["permit.resume"]),
            ask("extend_permit", "gives a permit a later end. Only its first issuer can.", &["id", "by", "end"], &["permit.extend"]),
            ask("close_permit", "closes a returned permit after its test.", &["id", "by", "passed", "note"], &["permit.close"]),
            ask("cancel_permit", "cancels a request.", &["id", "why"], &["permit.cancel"]),
            ask("accept_risk", "accepts a risk over the limit that was asked for.", &["id", "by", "until", "note"], &["risk.accept"]),
            ask("reject_risk", "refuses the acceptance.", &["id", "note"], &["risk.accept"]),
            ask("withdraw_risk", "ends an acceptance.", &["id", "note"], &["risk.accept"]),
            ask("start_job", "starts a job when nothing is in the way.", &["id"], &["job.go"]),
            ask("finish_job", "ends a job.", &["id", "by", "lesson"], &["job.go"]),
            ask("release_hold", "lets work go past a hold.", &["id", "step", "by"], &["job.go"]),
            ask("send_back", "sends an inspection that waits for approval back.", &["id", "why"], &["inspection.sendback"]),
        ],
    },
    Edit {
        name: "quality_safety_delete",
        does: "Deletes for good. Archive instead when the user may want it back.",
        props: || json!({ "ids": ids(), "series": flag("For actions: true also deletes the later ones of a repeating action.") }),
        acts: &[
            ask("inspections", "deletes inspections. Their actions stay.", &["ids"], &["inspection.delete"]),
            ask("checklists", "deletes checklists. Inspections keep their form.", &["ids"], &["checklist.delete"]),
            ask("risks", "deletes risks that are drafts.", &["ids"], &["risk.delete"]),
            ask("controls", "deletes controls. The risks they lowered are scored again.", &["ids"], &["control.delete"]),
            ask("actions", "deletes actions.", &["ids", "series"], &["action.delete"]),
            ask("jobs", "deletes jobs that have not begun or were cancelled.", &["ids"], &["job.delete"]),
            ask("meetings", "deletes records of meetings.", &["ids"], &["meeting.delete"]),
            ask("clear_sample", "takes all example data away. The user's own records stay.", &[], &["sample.clear"]),
        ],
    },
    Edit {
        name: "quality_safety_settings",
        does: with_people!("Settings, people and example data."),
        props: || {
            json!({
                "settings": object("Only the fields to change: {me: Person, due: {high, medium, low: days, 0 to 365 or null}, soon: minutes before the end of a permit, review: days before a review, types: {<kind of permit>: {checks: [text], reading: {label, every: minutes}|null, test, max: hours}}, levels: {likelihood: [5 names], severity: [5 names]}}."),
                "id": id(), "name": text("Name of the person."), "dept": text("Department."), "hidden": flag("true hides the person from the lists.")
            })
        },
        acts: &[
            act("save", "changes settings. New kinds of permits apply to new requests.", &["settings"], &["prefs.save"]),
            act("save_person", "adds a person, or changes one with `id`.", &["id", "name", "dept", "hidden"], &["person.save"]),
            act("load_sample", "adds example data of a made-up shop, when there is none.", &[], &["sample.load"]),
        ],
    },
];

const FILES: &str = "Photos and signatures are only added and looked at on the screen.";
const WRITES: &str = "It asks the model to write a draft for the screen. An assistant writes it by itself and saves it with the other tools.";

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("inspection.approve", SIGNED),
    ("job.sign", SIGNED),
    ("file.add", FILES),
    ("file.get", FILES),
    ("job.draftcheck", "It keeps what is typed in the open form."),
    ("sheet.read", "An assistant reads the user's file by itself and adds the rows with add_risks."),
    ("sheet.check", "add_risks checks the rows the same way."),
    ("share.dates", "Other plugins ask for it; find shows the same dates."),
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

/// Without what only `get` needs to give.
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

// ---------- reading ----------

pub fn run(app: &App, tool: &str, args: &Value) -> Rpc {
    let env = app.env();
    let ask = |method: &str, args: Value| {
        let mut out = Value::Null;
        app.write(|c| {
            out = call(c, &env, method, &args)?;
            Ok(Value::Null)
        })
        .map(|_| out)
    };
    match tool {
        "quality_safety_overview" => {
            let (today, state) = (ask("today", args.clone())?, ask("state", json!({}))?);
            let n = list(&today["todo"]).count();
            let mut out = today;
            for key in ["today", "me", "people", "checklists", "registers", "sample", "empty", "prefs", "types", "levels"] {
                out[key] = state[key].clone();
            }
            done(format!("{n} things need a look now."), out)
        }
        "quality_safety_find" => {
            let kind = s(args, "kind");
            let out = match kind.as_str() {
                "ready" | "packs" => ask(&kind, json!({}))?,
                "staff" | "stock" => settled(&env, app.call(&kind, args))?,
                "lessons" => ask("job.lessons", args.clone())?,
                _ => {
                    let mut args = args.clone();
                    args["limit"] = json!(args["limit"].as_u64().unwrap_or(50).clamp(1, 200));
                    ask("list", args)?
                }
            };
            let n = list(&out["rows"]).count();
            done(format!("{n} of {} rows.", out["total"].as_u64().unwrap_or(n as u64)), out)
        }
        "quality_safety_get" => match args["kind"].as_str().unwrap_or_default() {
            "ready" => done("A checklist that comes with the plugin.", ask("ready.get", args.clone())?),
            "again" => done("Nothing was saved. Change the time and send it with `request`.", ask("permit.again", args.clone())?),
            _ => {
                let mut out = ask("get", args.clone())?;
                out["history"] = ask("history", args.clone())?["rows"].clone();
                done(labelled(&out), out)
            }
        },
        _ => {
            let out = ask("export", args.clone())?;
            let file = s(&out, "file");
            Ok(json!({ "summary": format!("{} is saved in the downloads.", file.rsplit('/').next().unwrap_or_default()), "result": {}, "files": [file] }))
        }
    }
}

fn labelled(r: &Value) -> String {
    [s(r, "no"), s(r, "title")].join(" ").trim().to_string()
}

// ---------- changing ----------

const PERSON_KEYS: [&str; 7] = ["by", "assignee", "holder", "lead", "inspector", "owner", "me"];

/// A person given only as a name is meant as `{name}`.
fn people(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        for (key, x) in o.iter_mut() {
            match x {
                Value::String(name) if PERSON_KEYS.contains(&key.as_str()) => *x = json!({ "name": name }),
                Value::Array(all) if key == "crew" => all.iter_mut().filter(|p| p.is_string()).for_each(|p| *p = json!({ "name": p })),
                Value::Object(_) => people(x),
                _ => {}
            }
        }
    }
}

/// The arguments of the method from those of the action.
fn arguments(tool: &str, action: &str, args: &Value) -> Value {
    let mut out: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    out.remove("action");
    let mut rename = |from: &str, to: &str| {
        if let Some(v) = out.remove(from) {
            out.insert(to.into(), v);
        }
    };
    match (tool, action) {
        ("quality_safety_inspection", "edit") => rename("head", "set"),
        ("quality_safety_inspection", "answer") => rename("answer", "set"),
        ("quality_safety_inspection", "decide") => rename("leave", "skip"),
        ("quality_safety_risk", "save_risk") => rename("risk", "set"),
        ("quality_safety_risk", "add_risks") => rename("register_id", "register"),
        ("quality_safety_risk", "save_control") => {
            rename("control", "set");
            rename("risk_id", "risk");
        }
        ("quality_safety_risk", "link_control") => {
            rename("control_id", "control");
            rename("link", "set");
        }
        ("quality_safety_risk", "save_register") => {
            for (k, v) in args["register"].as_object().into_iter().flatten() {
                out.insert(k.clone(), v.clone());
            }
        }
        ("quality_safety_job", "save") => rename("job", "set"),
        ("quality_safety_job", "save_meeting") => rename("meeting", "set"),
        ("quality_safety_job", "cancel") => drop(out.insert("to".into(), json!("cancel"))),
        ("quality_safety_permit", "request") => rename("permit", "set"),
        ("quality_safety_permit", "lock") => {
            rename("worker", "who");
            rename("locked", "on");
        }
        ("quality_safety_action", "save") => rename("item", "set"),
        ("quality_safety_settings", "save") => rename("settings", "set"),
        _ => {}
    }
    let mut out = Value::Object(out);
    people(&mut out);
    out
}

fn method(tool: &str, action: &str) -> Out<&'static str> {
    let acts = EDITS.iter().filter(|e| e.name == tool).flat_map(|e| e.acts);
    acts.into_iter().find(|a| a.name == action).and_then(|a| a.covers.first().copied()).ok_or_else(|| tell(format!("unknown action: {action}")))
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let method = method(a.tool, a.action)?;
    let mut args = arguments(a.tool, a.action, a.args);
    let env = a.app.env();
    let work = |method: &'static str, args: Value, env: Env| {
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
    let card = match a.tool {
        "quality_safety_authorize" => authorize(a, &env, &mut args)?,
        "quality_safety_delete" => delete(a, &env, &args)?,
        _ => return Ok(Plan::quiet(work(method, args, env))),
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
    Ok(Plan::card(card.title, card.rows, &touches, work(method, args, env)))
}

struct Card {
    title: String,
    rows: Vec<(String, String)>,
    /// Ids and revisions of everything the card speaks of.
    touches: Vec<(i64, i64)>,
}

/// Rows without words are left out.
fn rows(a: &Asked, all: Vec<(&str, String)>) -> Vec<(String, String)> {
    all.into_iter().filter(|r| !r.1.trim().is_empty()).map(|(key, v)| (a.t(&format!("card.{key}"), &[]), v)).collect()
}

fn joined(v: &Value, of: impl Fn(&Value) -> String) -> String {
    list(v).map(of).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
}

fn read(a: &Asked, env: &Env, kind: &str, id: &Value) -> Rpc {
    call(a.db, env, "get", &json!({ "kind": kind, "id": id }))
}

fn touched<'v>(all: impl IntoIterator<Item = &'v Value>) -> Vec<(i64, i64)> {
    all.into_iter().filter_map(|r| Some((r["id"].as_i64()?, r["rev"].as_i64().unwrap_or(0)))).collect()
}

/// The person as they will be written, also when only the id was given.
fn person(a: &Asked, v: &Value) -> Out<String> {
    Ok(match v["id"].as_i64() {
        Some(id) => store::get(a.db, "person", id).map_err(|_| tell("There is no person with this id."))?.title,
        None => s(v, "name"),
    })
}

fn authorize(a: &Asked, env: &Env, args: &mut Value) -> Out<Card> {
    let kind = match a.action {
        "issue_permit" | "resume_permit" | "extend_permit" | "close_permit" | "cancel_permit" => "permit",
        "accept_risk" | "reject_risk" | "withdraw_risk" => "risk",
        "send_back" => "inspection",
        _ => "job",
    };
    let r = read(a, env, kind, &args["id"])?;
    args["rev"] = r["rev"].clone();
    let by = person(a, &args["by"])?;
    let mut touches = touched([&r]);
    let mut out = vec![(kind, labelled(&r))];
    let points = joined(&r["points"], |p| [s(p, "name"), s(p, "place")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "));
    if kind == "permit" {
        out.push(("type", a.t(&format!("hazard.{}", s(&r, "type")), &[])));
        out.push(("place", [s(&r, "zone"), s(&r, "place")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")));
        out.push(("time", format!("{} – {}", day_time(&r["start"]), day_time(&r["end"]))));
        out.push(("holder", name(&r["holder"])));
        out.push(("crew", joined(&r["crew"], name)));
    }
    let title = match a.action {
        "issue_permit" => {
            args["checks"] = list(&r["form"]["checks"]).map(|_| true).collect();
            args["overlaps"] = list(&r["overlaps"]).map(|o| o["id"].clone()).collect();
            for o in list(&r["overlaps"]) {
                touches.extend(touched([&store::get(a.db, "permit", o["id"].as_i64().unwrap_or(0))?.base()]));
            }
            let overlaps = joined(&r["overlaps"], |o| format!("{} ({})", labelled(o), s(o, "zone")));
            out.push(("issuer", by));
            out.push(("points", joined(&r["points"], |p| format!("{} · {} {} · {}", s(p, "name"), p["method"].as_str().map(|m| a.t(&format!("method.{m}"), &[])).unwrap_or_default(), s(p, "value"), name(&p["by"])))));
            out.push(("checks", joined(&r["form"]["checks"], |c| format!("✓ {}", c.as_str().unwrap_or_default()))));
            out.push(("overlaps", if overlaps.is_empty() { a.t("card.none", &[]) } else { overlaps }));
            "issue"
        }
        "resume_permit" | "extend_permit" => {
            args["rechecked"] = json!(true);
            out.push(("why", s(&r["pause"], "why")));
            out.push(("new_end", s(args, "end").replace('T', " ")));
            out.push(("by", by));
            out.push(("rechecked", points));
            if a.action == "resume_permit" { "resume" } else { "extend" }
        }
        "close_permit" => {
            let ok = args["passed"] != false;
            args["ok"] = json!(ok);
            out.push(("by", by));
            out.push(("test", format!("{}: {}", s(&r["form"], "test"), a.t(if ok { "card.test_ok" } else { "card.test_bad" }, &[]))));
            out.push(("seen", s(args, "note")));
            "close"
        }
        "cancel_permit" => {
            out.push(("why", s(args, "why")));
            "cancel_permit"
        }
        "accept_risk" | "reject_risk" | "withdraw_risk" => {
            let step = a.action.trim_end_matches("_risk");
            args["step"] = json!(step);
            let asked = &r["acceptance"];
            let given = |own: String, before: String| if own.is_empty() { before } else { own };
            for c in list(&r["controls"]).filter_map(|c| c["id"].as_i64()) {
                touches.extend(touched([&store::get(a.db, "control", c)?.base()]));
            }
            out.push(("left", format!("{} {}", r["left"]["score"], a.t(&format!("level.{}", r["left"]["level"]), &[]))));
            out.push(("why", s(asked, "why")));
            out.push(("approver", given(by, name(&asked["by"]))));
            out.push(("until", given(s(args, "until"), s(asked, "until"))));
            out.push(("seen", s(args, "note")));
            step
        }
        "send_back" => {
            out.push(("why", s(args, "why")));
            "send_back"
        }
        action => {
            let to = action.split('_').next().unwrap_or_default();
            args["to"] = json!(to);
            for p in list(&r["permits"]) {
                touches.extend(touched([p]));
            }
            let permits = joined(&r["permits"], |p| format!("{} · {}", labelled(p), a.t(&format!("status.{}", if p["status"] == "closed" { "permit_closed" } else { p["status"].as_str().unwrap_or_default() }), &[])));
            out.push(("place", s(&r, "place")));
            out.push(("crew", joined(&r["crew"], name)));
            out.push(("permits", permits));
            match to {
                "start" => {
                    out.push(("controls", joined(&r["controls"], |c| if r["check"]["answers"][s(c, "key")] == true { format!("✓ {}", s(c, "name")) } else { String::new() })));
                    out.push(("confirmed", joined(&r["steps"], |t| list(&t["controls"]).filter_map(Value::as_str).map(|c| format!("✓ {}: {c}", s(t, "title"))).collect::<Vec<_>>().join("\n"))));
                }
                "finish" => {
                    args["locks_off"] = json!(true);
                    out.push(("locks_off", a.t("card.locks_off_yes", &[])));
                    out.push(("lesson", s(args, "lesson")));
                    out.push(("by", by));
                }
                _ => {
                    let step = list(&r["steps"]).find(|t| t["id"] == args["step"]).ok_or_else(|| tell("There is no step with this id."))?;
                    out.push(("step", s(step, "title")));
                    out.push(("controls", joined(&step["controls"], |c| c.as_str().unwrap_or_default().to_string())));
                    out.push(("by", if by.is_empty() { name(&r["review"]["who"]) } else { by }));
                }
            }
            to
        }
    };
    Ok(Card { title: a.t(&format!("card.{title}"), &[]), rows: rows(a, out), touches })
}

fn delete(a: &Asked, env: &Env, args: &Value) -> Out<Card> {
    let forever = a.t("card.forever", &[]);
    if a.action == "clear_sample" {
        let all = plugin_kit::db::all(a.db, "SELECT id, rev FROM records WHERE sample = 1 ORDER BY id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        let words = vec![("count", all.len().to_string()), ("effect", format!("{}\n{forever}", a.t("card.sample_effect", &[])))];
        return Ok(Card { title: a.t("card.clear_sample", &[]), rows: rows(a, words), touches: all });
    }
    let kind = a.action.trim_end_matches('s');
    let mut all = vec![];
    for id in store::ids(args) {
        all.push(read(a, env, kind, &json!(id))?);
    }
    let mut items: Vec<String> = all.iter().take(20).map(labelled).collect();
    if all.len() > 20 {
        items.push(a.t("card.more", &[("n", (all.len() - 20).to_string())]));
    }
    let mut effect = vec![];
    let mut touches = touched(&all);
    let sum = |key: &str| all.iter().map(|r| r[key].as_array().map_or_else(|| r[key].as_u64().unwrap_or(0) as usize, Vec::len)).sum::<usize>();
    match kind {
        "inspection" if sum("actions") > 0 => effect.push(a.t("card.actions_stay", &[("n", sum("actions").to_string())])),
        "checklist" if sum("used") > 0 => effect.push(a.t("card.inspections_stay", &[("n", sum("used").to_string())])),
        "control" => {
            let mut hit: Vec<&Value> = all.iter().flat_map(|c| list(&c["risks"])).collect();
            hit.sort_by_key(|r| r["id"].as_i64());
            hit.dedup_by_key(|r| r["id"].as_i64());
            for r in &hit {
                touches.extend(touched([&store::get(a.db, "risk", r["id"].as_i64().unwrap_or(0))?.base()]));
            }
            if !hit.is_empty() {
                let names = hit.iter().map(|r| labelled(r)).collect::<Vec<_>>().join(", ");
                effect.push(a.t("card.rescored", &[("n", hit.len().to_string()), ("names", names)]));
            }
        }
        "action" if args["series"] == true => effect.push(a.t("card.series_effect", &[])),
        _ => {}
    }
    effect.push(forever);
    let title = if kind == "action" && args["series"] == true { "card.delete_series".to_string() } else { format!("card.delete_{}", a.action) };
    Ok(Card { title: a.t(&title, &[]), rows: rows(a, vec![("count", all.len().to_string()), ("items", items.join("\n")), ("effect", effect.join("\n"))]), touches })
}
