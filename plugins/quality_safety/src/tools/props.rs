//! The arguments of every tool, down to the fields inside. `check` holds what comes in against them.
use super::check::{DAY, INSTANT, MOMENT, TIME};
use crate::ptypes::KINDS;
use crate::{actions, form, permits, ready, risks};
use plugin_kit::serde_json::{Map, Value, json};

const ROWS: i64 = 200;
const STATUSES: [&str; 4] = ["draft", "open", "closed", "archived"];

// ---------- values ----------

/// Where the name of a field says enough, `about` is empty.
fn said(mut v: Value, about: &str) -> Value {
    if !about.is_empty() {
        v["description"] = json!(about);
    }
    v
}

fn text(about: &str) -> Value {
    said(json!({ "type": "string" }), about)
}

fn whole(about: &str) -> Value {
    said(json!({ "type": "integer" }), about)
}

fn between(from: i64, to: i64, about: &str) -> Value {
    said(json!({ "type": "integer", "minimum": from, "maximum": to }), about)
}

fn flag(about: &str) -> Value {
    said(json!({ "type": "boolean" }), about)
}

fn choice(of: &[&str], about: &str) -> Value {
    said(json!({ "type": "string", "enum": of }), about)
}

fn day(about: &str) -> Value {
    said(json!({ "type": "string", "pattern": DAY }), format!("{about} YYYY-MM-DD.").trim())
}

fn moment(about: &str) -> Value {
    said(json!({ "type": "string", "pattern": MOMENT }), format!("{about} YYYY-MM-DDTHH:MM.").trim())
}

fn list(of: Value, about: &str) -> Value {
    said(json!({ "type": "array", "items": of }), about)
}

fn texts(about: &str) -> Value {
    list(json!({ "type": "string" }), about)
}

fn numbers(about: &str) -> Value {
    list(json!({ "type": "integer" }), about)
}

fn choices(of: &[&str], about: &str) -> Value {
    list(json!({ "type": "string", "enum": of }), about)
}

/// Only the named fields are taken.
fn object(fields: Value, about: &str) -> Value {
    said(json!({ "type": "object", "properties": fields, "additionalProperties": false }), about)
}

fn needing(mut object: Value, need: &[&str]) -> Value {
    object["required"] = json!(need);
    object
}

fn keyed(of: Value, about: &str) -> Value {
    said(json!({ "type": "object", "additionalProperties": of }), about)
}

/// Null is taken too: it empties the field.
fn or_null(mut v: Value) -> Value {
    v["type"] = json!([v["type"], "null"]);
    if let Some(all) = v["enum"].as_array_mut() {
        all.push(Value::Null);
    }
    v
}

const PERSON: &str = "A person: the name, or {id} from quality_safety_people. A name that is not there becomes a new person.";

fn person(about: &str) -> Value {
    let from = json!({ "type": "object", "properties": { "plugin": { "type": "string" }, "id": { "type": ["string", "integer"] } }, "additionalProperties": false, "description": "From a row with `staff`." });
    json!({ "description": format!("{about} {PERSON}").trim(), "anyOf": [{ "type": "string", "minLength": 1 },
        { "type": "object", "properties": { "id": { "type": "integer" }, "name": { "type": "string", "minLength": 1 }, "dept": { "type": "string" }, "from": from }, "additionalProperties": false }] })
}

fn person_or_none(about: &str) -> Value {
    let mut out = person(about);
    if let Some(ways) = out["anyOf"].as_array_mut() {
        ways.push(json!({ "type": "null" }));
    }
    out
}

fn id() -> Value {
    whole("The `id` of the record, not its number such as AC-0001.")
}

fn ids() -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 500, "description": "The `id` of each record." })
}

fn rev() -> Value {
    whole("Optional: the `rev` you read. When the record has changed since, nothing is saved and you are told.")
}

fn on() -> Value {
    flag("true archives, false brings back. True without it.")
}

fn reason() -> Value {
    text("The reason.")
}

fn with(first: Value, more: Value) -> Value {
    let mut all: Map<String, Value> = first.as_object().cloned().unwrap_or_default();
    all.extend(more.as_object().cloned().unwrap_or_default());
    Value::Object(all)
}

// ---------- reading ----------

/// What every tool that reads one kind takes besides its own filters.
fn reading(own: Value) -> Value {
    with(json!({ "id": whole("One record in full with its history, by its `id`. Alone.") , "text": text("Words that must all be in the row.") }),
        with(own, json!({ "offset": json!({ "type": "integer", "minimum": 0, "description": "Rows to skip." }), "limit": between(1, ROWS, "At most this many rows, 50 without it.") })))
}

fn archived() -> Value {
    flag("true lists only the archived ones.")
}

fn source() -> Value {
    needing(object(json!({ "kind": choice(&["inspection", "risk", "job", "permit", "action"], ""), "id": whole(""), "item": text("Id of the question, for an inspection.") }), "The record it comes from."), &["kind", "id"])
}

pub fn overview() -> Value {
    json!({ "days": { "type": "integer", "enum": [7, 30, 90], "description": "The period of the two rates, 30 without it." } })
}

pub fn inspections() -> Value {
    reading(json!({ "status": choice(&["open", "approval", "done"], "approval: waits for the approval."), "checklist": whole("Id of a checklist."), "place": text("The whole name of a place."), "inspector": whole("Id of a person."),
        "approver": whole("Id of a person."), "from": day("First day."), "to": day("Last day."), "archived": archived(), "sort": choice(&["updated", "title", "score", "started", "finished"], "") }))
}

pub fn checklists() -> Value {
    let keys: Vec<&str> = ready::KEYS.iter().map(|k| k.0).collect();
    reading(json!({ "ready": flag("true lists the ones that come with the plugin instead. Alone."), "key": choice(&keys, "The whole form of one that comes with the plugin. Alone."), "archived": archived(), "sort": choice(&["updated", "title"], "") }))
}

pub fn actions() -> Value {
    reading(json!({ "open": flag("true: only those that are to do or under way."), "status": choice(actions::STATES, ""), "due": choice(&["late", "today", "week", "none"], "week: due within 7 days. none: without a due date."), "type": choice(actions::TYPES, ""),
        "priority": choice(actions::PRIORITIES, ""), "assignee": whole("Id of a person."), "place": text("The whole name of a place."), "label": text("One label."), "from": day("First due day."), "to": day("Last due day."),
        "source": source(), "archived": archived(), "sort": choice(&["due", "priority", "created"], "") }))
}

pub fn registers() -> Value {
    reading(json!({ "archived": archived() }))
}

pub fn risks() -> Value {
    let cell = object(json!({ "which": choice(&["left", "now"], "left: with the controls, which is meant without it. now: without them."), "likelihood": between(1, 5, ""), "severity": between(1, 5, "") }), "Open risks in one cell of the table.");
    reading(json!({ "status": choice(&STATUSES, "Without it, all but the archived ones."), "register": whole("Id of a register."), "category": text("The whole name."), "place": text("The whole name of a place."), "over": flag("true: over the level that is accepted."),
        "bare": flag("true: open and without controls."), "noaction": flag("true: open and without an open action."), "review": flag("true: due for review."), "cell": needing(cell, &["likelihood", "severity"]),
        "packs": flag("true gives risks by trade that come with the plugin, for `add` of quality_safety_edit_risk. Alone."), "sort": choice(&["left", "title", "next_review"], "left: the highest first.") }))
}

pub fn controls() -> Value {
    reading(json!({ "health": choice(&["good", "watch", "failed", "unknown"], "What its checks say."), "type": choice(risks::TYPES, ""), "state": choice(risks::STATES, ""), "archived": archived() }))
}

pub fn jobs() -> Value {
    let near = object(json!({ "title": text(""), "place": text(""), "hazards": choices(KINDS, "") }), "What earlier jobs of this title, or at this place with one of these hazards, left for the next one. Alone.");
    reading(json!({ "status": choice(&["ready", "stopped", "working", "done", "cancelled"], "stopped: something stands in the way."), "from": day("First day."), "to": day("Last day."), "lessons": near }))
}

pub fn meetings() -> Value {
    reading(json!({ "from": day("First day."), "to": day("Last day.") }))
}

pub fn permits() -> Value {
    reading(json!({ "status": choice(&["asked", "working", "paused", "expired", "returned", "closed", "cancelled"], ""), "tile": choice(&["soon", "close"], "soon: ends soon. close: expired or returned, and still to be closed."), "type": choice(KINDS, ""), "zone": text("The whole name of a zone."),
        "again": whole("Id of an old permit: gives the `set` to request the same once more. Nothing is saved. Alone."), "archived": archived(), "sort": choice(&["new", "soon", "type"], "") }))
}

pub fn people() -> Value {
    reading(json!({ "hidden": flag("true: only hidden ones, false: only the others."), "staff": flag("true gives people of the HR records plugin who are not in the list yet. Only with `text`.") }))
}

pub fn none() -> Value {
    json!({})
}

pub fn stock() -> Value {
    json!({ "text": text("Words that are all in the name or the article number.") })
}

pub fn dates() -> Value {
    let instant = |about: &str| json!({ "type": "string", "format": INSTANT, "description": about });
    json!({ "from": instant("The moment it begins, RFC 3339 with its offset."), "to": instant("The moment it ends, not counted.") })
}

pub fn export() -> Value {
    json!({ "what": choice(&["inspection", "meeting", "job", "permit", "tag", "list", "form", "photo"], "A report of one record, the tag of a permit to hang at the place of work, a list, the empty form for importing risks, or one photo."),
        "id": id(), "photo": text("For photo: its id, from `photos` of an inspection or an action."),
        "kind": choice(&["inspection", "checklist", "action", "risk", "control", "job", "meeting", "permit", "person"], "For a list."),
        "filter": json!({ "type": "object", "description": "For a list: the filters of the tool that reads this kind, such as {\"status\": \"done\"}." }),
        "as": choice(&["pdf", "docx", "csv", "xlsx"], "inspection: pdf, docx or csv. meeting, job, permit: pdf or docx. tag: pdf. list: csv. form: xlsx or csv. Not for a photo.") })
}

// ---------- changing ----------

/// The whole form of a checklist, to hold what comes in against.
pub fn form() -> Value {
    fn item(depth: usize) -> Value {
        let number = || json!({ "type": ["number", "null"] });
        let when = json!({ "op": choice(&["is", "over", "under", "between"], ""), "options": texts(""), "a": number(), "b": number() });
        let need = json!({ "note": flag(""), "photo": flag(""), "action": flag("") });
        let inside = if depth == 0 { json!({ "type": "array", "maxItems": 0, "items": {} }) } else { list(item(depth - 1), "") };
        let rule = needing(object(json!({ "when": needing(object(when, ""), &["op"]), "need": object(need, ""), "items": inside }), ""), &["when"]);
        let option = json!({ "id": text(""), "text": text(""), "score": { "type": "number" }, "color": choice(form::COLORS, ""), "flag": flag(""), "na": flag("") });
        let spec = json!({ "unit": text(""), "target": number(), "low": number(), "high": number(), "min": number(), "max": number() });
        needing(object(json!({ "id": text(""), "ask": text(""), "type": choice(form::TYPES, ""), "must": flag(""), "help": text(""), "options": list(needing(object(option, ""), &["text"]), ""), "score": { "type": "number" }, "scored": flag(""),
            "range": or_null(object(json!({ "min": number(), "max": number(), "step": number() }), "")), "spec": or_null(object(spec, "")), "samples": between(1, 50, ""), "stock": flag(""), "rules": list(rule, "") }), ""), &["ask", "type"])
    }
    let items = || list(item(form::DEPTH_MAX), "");
    let section = object(json!({ "id": text(""), "title": text(""), "gate": flag(""), "items": items() }), "");
    let page = object(json!({ "id": text(""), "title": text(""), "sections": list(section, "") }), "");
    needing(object(json!({ "description": text(""), "approval": flag(""), "cover": items(), "pages": list(page, "") }), ""), &["pages"])
}

const FORM: &str = "{description, approval: bool, cover: [Item], pages: [{id, title, sections: [{id, title, gate: bool, items: [Item]}]}]}. gate: the next section stays locked until this one passes. \
Item: {id, ask, type: choice|multi|check|text|number|slider|date|signature|photo|measure, must: bool, help, options: [{id, text, score, color: green|red|blue|yellow|gray, flag: bool, na: bool}] (2 to 10, for choice and multi), score (check), scored: bool (slider), \
range: {min, max, step} (slider), spec: {unit, target, low, high, min, max} (measure; min and max are the critical limits), samples: 1 to 50, stock: bool, rules: [{when: {op: is|over|under|between, options: [option id], a, b}, need: {note, photo, action: bool}, items: [Item]}]}. \
ids are short texts such as p1, s1, i1, each once in a checklist. flag: this answer is a problem. At most 200 items.";

pub fn edit_checklist() -> Value {
    json!({ "id": id(), "rev": rev(), "ids": ids(), "on": on(), "title": text("Name of the checklist."), "form": { "type": "object", "description": FORM }, "key": text("Key of a checklist that comes with the plugin, from quality_safety_checklists with `ready`.") })
}

pub fn edit_inspection() -> Value {
    let make = json!({ "item": text("Id of the question."), "title": text(""), "description": text(""), "type": choice(actions::TYPES, ""), "priority": choice(actions::PRIORITIES, ""), "assignee": person_or_none(""), "due": or_null(day("")) });
    let link = needing(object(json!({ "item": text("Id of the question."), "action": whole("Id of the action.") }), ""), &["item", "action"]);
    json!({
        "id": id(), "rev": rev(), "ids": ids(), "on": on(), "checklist": whole("Id of the checklist."), "key": text("Instead of `checklist`: key of one that comes with the plugin."), "control": whole("Optional: id of the control this inspection checks."),
        "head": object(json!({ "title": text(""), "at": moment(""), "inspector": person_or_none(""), "place": text(""), "doc_no": text("Number of the document."), "note": text("") }), "Only the fields to change."),
        "item": text("Id of the question, from the form."),
        "answer": object(json!({ "value": { "description": "Option id for choice, [option id] for multi, true for check, a number, a text, YYYY-MM-DDTHH:MM for date, null to take the answer back." }, "note": text(""),
            "photos": texts("Ids of the photos that stay. New ones are added on the screen."), "seen": flag("true: the guidance was read.") }), "Only the fields to change."),
        "sample": json!({ "type": "integer", "minimum": 1, "maximum": 50, "description": "Which sample was measured, from 1." }), "value": json!({ "type": "number", "description": "The measured value in the unit of the question." }),
        "skip": text("Instead of `value`: why this sample is skipped."), "reading": text("Id of a reading to correct, within 15 minutes."),
        "section": text("Id of the section."), "why": reason(),
        "make": list(needing(object(make, ""), &["item", "title"]), "Actions to make. Without `due` they get the usual days of their priority."),
        "link": list(link, "Problems an open action already deals with."), "leave": texts("Ids of questions whose problem needs no action."),
        "summary": or_null(object(json!({ "bad": text("What did not conform."), "todo": text("What has to be done."), "next": text("What would go better next time.") }), "At most 3 lines each. Null takes it out."))
    })
}

pub fn edit_register() -> Value {
    json!({ "id": id(), "rev": rev(), "on": on(), "set": object(json!({ "title": text(""), "scope": text("What it is about."), "accept": or_null(between(1, 4, "The highest level that is accepted, 1 low to 4 very high.")), "cycle": cycle() }), "Only the fields to change. A new one needs `title`.") })
}

fn cycle() -> Value {
    json!({ "type": "integer", "enum": risks::CYCLES, "description": "Months between reviews, 0 for none." })
}

pub fn edit_risk() -> Value {
    let level = |about: &str| or_null(between(1, 5, about));
    let own = json!({ "title": text(""), "hazard": text("What can hurt or go wrong."), "description": text(""), "category": text(""), "place": text(""), "owner": person_or_none(""), "likelihood": level(""), "severity": level("") });
    let control = needing(object(json!({ "name": text(""), "type": choice(risks::TYPES, "") }), ""), &["name"]);
    json!({
        "id": id(), "rev": rev(), "ids": ids(),
        "set": object(with(own, json!({ "register": whole("Id of the register, the first one without it."), "target": or_null(object(json!({ "likelihood": between(1, 5, ""), "severity": between(1, 5, "") }), "Where it should come to.")), "cycle": cycle() })), "Only the fields to change. A new one needs `title`."),
        "register": whole("Id of the register, the first one without it."),
        "rows": { "type": "array", "minItems": 1, "maxItems": risks::ROWS_MAX, "description": "They come in as drafts. The same title at the same place is skipped, and so is a row whose likelihood or severity is not from 1 to 5: `skipped` says why.",
            "items": needing(object(json!({ "title": text(""), "hazard": text(""), "description": text(""), "category": text(""), "place": text(""), "owner": person_or_none(""), "likelihood": { "description": "1 to 5." }, "severity": { "description": "1 to 5." }, "controls": list(control, "") }), ""), &["title"]) },
        "to": choice(&["open", "closed", "archived", "draft"], "open needs likelihood and severity, closed needs `why`."), "why": reason(),
        "control": whole("Id of the control."),
        "link": object(json!({ "side": choice(risks::SIDES, "prevent: makes it less likely. limit: makes the harm smaller."), "key": flag("A main control."), "weight": choice(risks::GRADES, "") }), ""), "off": flag("true takes the link away."),
        "result": choice(risks::REVIEWS, ""), "note": text("Note."),
        "by": person("Who approves it."), "step": choice(&["draft", "ask"], "draft keeps it, ask asks for the acceptance."), "until": day("The last day of the acceptance, from tomorrow. For accept: when it differs from the one asked for.")
    })
}

pub fn edit_control() -> Value {
    let percent = |about: &str| json!({ "type": "number", "minimum": 0, "maximum": 100, "description": about });
    json!({
        "id": id(), "rev": rev(), "ids": ids(),
        "set": object(json!({ "title": text(""), "description": text(""), "owner": person_or_none(""), "type": choice(risks::TYPES, ""), "state": choice(risks::STATES, ""), "verify": choice(risks::VERIFY, "How it is checked."), "checklist": or_null(whole("Id, for verify checklist.")),
            "every": between(0, 3650, "Days between checks, 0 for none."), "evidence": choice(risks::GRADES, "How well its effect is shown."), "pass": percent("From this score of an inspection it passes."), "part": percent("From this score it passes in part.") }), "Only the fields to change. A new one needs `title`."),
        "risk": whole("Optional: id of a risk to link it to."),
        "result": choice(risks::RESULTS, ""), "date": day("The day of the check, not in the future. Today without it."), "by": person("Who checked."), "note": text("Note.")
    })
}

pub fn edit_job() -> Value {
    let step = json!({ "id": text("Of a step that stays."), "title": text(""), "hazard": text("What can go wrong."), "controls": texts(""), "permits": choices(KINDS, ""), "hold": flag("true: work stops here until someone checked.") });
    json!({
        "id": id(), "rev": rev(), "ids": ids(),
        "set": object(json!({ "title": text(""), "place": text(""), "equipment": text(""), "lead": person_or_none("The supervisor."), "crew": list(person(""), ""), "hazards": choices(KINDS, ""), "risks": numbers("Ids of risks."), "day": day("") }), "Only the fields to change. A new one needs `title`."),
        "answers": keyed(json!({ "type": "boolean" }), "{<key of the control>: true when it is in place, false when not}. Every control of `controls` of the job needs an answer the user gave."),
        "differs": flag("Is anything different today?"), "differs_note": text("What is different. Needed when `differs` is true."), "by": person("Who checked."),
        "steps": { "type": "array", "maxItems": 50, "items": needing(object(step, ""), &["title"]), "description": "All steps in order. A change takes away the signatures." },
        "done": keyed(json!({ "type": "boolean" }), "{\"<step id>:<place of the control in the step, from 0>\": true|false}, as confirmed at the place of work."),
        "why": reason(), "step": text("Id of the step with the hold."), "lesson": text("Optional: what the next workers should know.")
    })
}

pub fn edit_meeting() -> Value {
    let point = needing(object(json!({ "key": choice(&["past", "new", "general"], ""), "answer": or_null(choice(&["yes", "no", "na"], "")), "note": text("") }), ""), &["key"]);
    json!({
        "id": id(), "rev": rev(), "ids": ids(),
        "set": object(json!({ "lead": person_or_none(""), "team": text(""), "at": moment(""), "topic": text(""), "notes": text(""), "agenda": list(point, "past: accidents before. new: new dangers. general: anything else."),
            "crew": list(needing(object(json!({ "who": person("") }), ""), &["who"]), "All who took part. Signatures are drawn on the screen and stay when you send the list again."), "jobs": numbers("Ids of jobs.") }), "Only the fields to change."),
        "finish": flag("true ends the meeting. Everyone in `crew` must have signed on the screen.")
    })
}

pub fn edit_permit() -> Value {
    let point = json!({ "id": text("Of a point that stays."), "name": text(""), "place": text(""), "energy": choice(permits::ENERGY, "") });
    json!({
        "id": id(), "rev": rev(), "ids": ids(), "on": on(),
        "set": object(json!({ "type": choice(KINDS, ""), "title": text(""), "description": text(""), "zone": text(""), "place": text(""), "equipment": text(""), "start": moment(""), "end": json!({ "type": "string", "pattern": TIME, "description": "HH:MM, the next day when it is not after the start." }),
            "holder": person("Who is responsible for the work."), "crew": list(person(""), ""), "points": list(needing(object(point, ""), &["name"]), "Where energy is cut off."), "extra": keyed(json!({ "type": "string" }), "{<key>: text}. The keys and the longest time are in `types` of quality_safety_settings."),
            "notes": text(""), "job": or_null(whole("Id of a job.")), "risks": numbers("Ids of risks.") }), "Only the fields to change. A new one needs `title` and `holder`."),
        "point": text("Id of the isolation point."), "method": choice(permits::METHODS, "dead: proved dead. tag: locked and tagged. pin: pinned. vent: pressure let out."),
        "value": text("The measured value, such as 0 V or O2 20.8%."), "by": person("Who checked, measured or decides: the issuer for issue."),
        "worker": whole("Id of the worker in `crew`."), "lock": text("Number of the lock."), "locked": flag("true puts the lock on, false takes it off."),
        "ok": flag("Did the reading pass? A failed one pauses the permit."), "why": reason(), "note": text("return: how the place of work was left. close: what was seen in the closing test."),
        "end": moment("The new end."), "passed": flag("Did the closing test pass? With false only the test is kept and the permit stays open.")
    })
}

pub fn edit_action() -> Value {
    let evidence = || choices(&["note", "photo"], "");
    json!({
        "id": id(), "rev": rev(), "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": actions::BULK_MAX, "description": "The `id` of each action." }, "on": on(),
        "set": object(json!({ "title": text(""), "description": text(""), "type": choice(actions::TYPES, ""), "priority": choice(actions::PRIORITIES, ""), "due": or_null(day("")), "time": or_null(json!({ "type": "string", "pattern": TIME, "description": "HH:MM" })), "assignee": person_or_none(""), "place": text(""),
            "labels": texts(""), "repeat": or_null(choice(actions::REPEATS, "Needs `due`.")), "need": object(json!({ "doing": evidence(), "done": evidence(), "cannot": evidence() }), "The evidence each state asks for."), "source": source() }),
            "Only the fields to change. A new one needs `title`, and without `due` it gets the usual days of its priority. `source` counts only for a new one."),
        "to": choice(actions::STATES, "The new state."), "note": text("Evidence for this change of state."),
        "assignee": person_or_none(""), "due": or_null(day("")), "text": text("The comment."), "ok": flag("Did it help?"), "series": flag("true also deletes the later ones of a repeating action.")
    })
}

pub fn edit_person() -> Value {
    json!({ "id": id(), "name": text("Name of the person."), "dept": text("Department."), "hidden": flag("true hides the person where people are picked.") })
}

pub fn edit_settings() -> Value {
    let days = || or_null(between(0, 365, ""));
    let extra = needing(object(json!({ "key": text("Of a field that stays."), "label": text(""), "must": flag(""), "options": texts("") }), ""), &["label"]);
    let kind = or_null(object(json!({ "checks": texts("What is checked before issuing."), "extra": list(extra, "What has to be filled in."), "reading": or_null(needing(object(json!({ "label": text(""), "every": between(1, 1440, "Minutes.") }), "Null for none."), &["label", "every"])),
        "test": text("The test before closing."), "max": between(1, 24, "The longest time in hours."), "point": choice(&["must", "may"], "Whether an isolation point is needed.") }), "Only the fields to change. Null brings back what comes with the plugin."));
    let kinds: Map<String, Value> = KINDS.iter().map(|k| (k.to_string(), kind.clone())).collect();
    let names = |about: &str| said(json!({ "type": "array", "items": { "type": "string" }, "minItems": 5, "maxItems": 5 }), about);
    json!({ "set": object(json!({ "me": person_or_none("The user."), "due": object(json!({ "high": days(), "medium": days(), "low": days() }), "Days a new action gets by its priority, null for none."), "soon": between(1, 1440, "Minutes before the end of a permit."),
        "review": between(0, 365, "Days before a review."), "types": object(Value::Object(kinds), "By kind of permit. New requests follow it."), "levels": object(json!({ "likelihood": names("The lowest first. Empty: the usual word."), "severity": names("") }), "") }), "Only the fields to change.") })
}
