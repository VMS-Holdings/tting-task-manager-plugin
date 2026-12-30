//! What each tool takes, and whether a call fits it.
use super::tell;
use crate::rpc::Out;
use chrono::NaiveDate;
use serde_json::{Map, Value, json};

pub const WITH_CARD: &str = "with_card";
pub const TABLES: [&str; 7] = ["jobs", "history", "overdue", "hours", "critical", "conditions", "changes"];
/// Rows a list tool gives at once.
pub const PAGE: usize = 100;

const TARGETS: [&str; 11] = ["vessel", "part", "def", "job", "completion", "hours", "stay", "comment", "file", "settings", "move"];

fn object(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn id(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn day(about: &str) -> Value {
    json!({ "type": "string", "format": "date", "description": format!("{about} YYYY-MM-DD.") })
}

fn text(most: usize, about: &str) -> Value {
    json!({ "type": "string", "maxLength": most, "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "minimum": 0, "description": about })
}

fn one_of(values: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn array(items: Value, least: usize, most: usize, about: &str) -> Value {
    json!({ "type": "array", "items": items, "minItems": least, "maxItems": most, "description": about })
}

/// The same, or null to empty it.
fn or_null(mut one: Value) -> Value {
    one["type"] = json!([one["type"], "null"]);
    one
}

fn with(mut props: Value, more: Value) -> Value {
    if let (Some(to), Value::Object(from)) = (props.as_object_mut(), more) {
        to.extend(from);
    }
    props
}

fn paged(props: Value) -> Value {
    with(props, json!({
        "limit": { "type": "integer", "minimum": 1, "maximum": PAGE, "description": "Rows at once, 100 when left out." },
        "offset": { "type": "integer", "minimum": 0, "description": "Rows to skip, for the next page." },
    }))
}

fn period() -> Value {
    json!({ "from": day("First day."), "to": day("Last day.") })
}

fn job_filter() -> Value {
    json!({
        "vessel": id("Vessel id from overview."),
        "component": id("Part id from parts; parts below it count too."),
        "rank": id("Rank id from overview."),
        "dept": id("Department id from overview."),
        "tab": one_of(&["active", "planned"], "`active`: overdue, due soon or waiting. `planned`: the rest."),
        "state": one_of(&["overdue", "soon", "moved", "waiting", "planned", "none"], "`waiting`: done, waits for approval. `moved`: its date was changed. `none`: no due date."),
        "type": one_of(&["critical", "class", "safety", "env", "approval", "vendor", "once"], "Only jobs of this kind."),
        "q": text(200, "Words in the job, part, vessel or code."),
    })
}

fn history_filter() -> Value {
    with(period(), json!({
        "vessel": id("Vessel id from overview."),
        "component": id("Part id from parts; parts below it count too."),
        "due_hours_from": number("Planned running hours, from."),
        "due_hours_to": number("Planned running hours, to."),
        "done_hours_from": number("Running hours when done, from."),
        "done_hours_to": number("Running hours when done, to."),
        "late": flag("true: only jobs done late."),
        "q": text(200, "Words in the job, part, note or person."),
    }))
}

fn change_filter() -> Value {
    with(period(), json!({
        "vessel": id("Vessel id from overview."),
        "component": id("Part id from parts; parts below it count too."),
        "target": one_of(&TARGETS, "What was changed."),
        "q": text(200, "Words in the name, person or values."),
    }))
}

fn intervals() -> Value {
    let cycle = object(json!({
        "kind": one_of(&["every", "hours", "yearly", "weekday", "condition", "once", "call"], "`every`: n units of the calendar. `hours`: n running hours. `yearly`: set days of the year. `weekday`: days of the week. `condition`: within n days once the part is `at` or worse. `once`: on one day. `call`: at every port call."),
        "n": number("For every, hours and condition."),
        "unit": one_of(&["day", "week", "month", "year"], "For every."),
        "base": one_of(&["done", "fixed"], "For every. `done`: counted from the day it was done. `fixed`: the dates stay."),
        "dates": array(json!({ "type": "string" }), 1, 12, "For yearly, MM-DD."),
        "days": array(json!({ "type": "integer", "minimum": 1, "maximum": 7 }), 1, 7, "For weekday, 1 is Monday."),
        "at": one_of(&["fair", "bad"], "For condition."),
        "on": day("For once."),
    }), &["kind"]);
    array(cycle, 0, 4, "How often. The earliest one counts. Empty: no due date.")
}

fn needs() -> Value {
    array(object(json!({ "name": text(120, "Spare part or tool."), "n": number("How many."), "unit": text(20, "Such as pcs or L.") }), &["name", "n"]), 0, 100, "Spare parts and tools needed.")
}

fn checklist() -> Value {
    array(json!({ "type": "string", "maxLength": 200 }), 0, 100, "Steps to tick off.")
}

fn timing() -> Value {
    one_of(&["any", "sea", "port", "dock"], "When it can be done.")
}

fn condition() -> Value {
    one_of(&["", "good", "fair", "bad"], "State of the part.")
}

fn part_fields() -> Value {
    json!({
        "id": id("Part id from parts. Leave out to add one."),
        "rev": id("`rev` the part had when you read it. When it changed since, nothing is saved."),
        "parent": or_null(id("Part it belongs to, null for the top.")),
        "name": text(120, "Name."),
        "critical": flag("Critical equipment. Counts for all jobs on it."),
        "class": flag("Watched by the classification society. Counts for all jobs on it."),
        "class_code": text(60, "Code of the classification society."),
        "counter": flag("It has its own running hours counter."),
    })
}

fn save() -> Value {
    let rev = id("`rev` it had when you read it. When it changed since, nothing is saved.");
    let vessel = json!({
        "id": id("Vessel id from overview. Leave out to add one."), "rev": rev, "name": text(120, "Name."), "no": id("Place in the list."), "team": text(60, "Team."),
        "kind": one_of(&["container", "bulk", "tanker", "general", "gas", "car", "passenger", "other"], "Kind of ship."),
        "budget": or_null(number("Most the maintenance of a month may cost.")),
    });
    let part = with(part_fields(), json!({
        "vessel": id("Vessel id from overview. Needed to add one."), "location": text(120, "Where it is on board."), "maker": text(120, "Maker."), "serial": text(120, "Serial number."),
        "condition": condition(), "condition_on": day("Day the state was seen."), "fleet_id": or_null(id("Shared part it stands for.")),
    }));
    let definition = json!({
        "id": id("Definition id from definitions. Leave out to add one."), "rev": rev, "component": id("Part id. On a part of a vessel the job is made at once. On a shared part, use apply afterwards."),
        "name": text(120, "What is done."), "rank": or_null(id("Rank id from overview.")), "by": one_of(&["crew", "vendor"], "Who does it."), "timing": timing(),
        "start_on": or_null(day("First due day.")), "warn_n": number("How long before the due day it counts as due soon."), "warn_unit": one_of(&["day", "week", "month", "hour"], "Unit of warn_n; `hour` is running hours."),
        "code": text(40, "Number or code."), "staff": or_null(id("People needed.")), "minutes": json!({ "type": "integer", "minimum": 0, "maximum": 60000, "description": "How long it takes." }),
        "cost": or_null(number("What it costs once.")), "description": text(4000, "What to do."), "checklist": checklist(), "parts": needs(), "intervals": intervals(),
        "flags": object(json!({ "critical": flag("Critical."), "class": flag("For the classification society."), "safety": flag("Safety."), "env": flag("Environment."), "approval": flag("Done only once approved.") }), &[]),
    });
    let stay = json!({
        "id": id("Stay id from year_plan. Leave out to add one."), "vessel": id("Vessel id from overview. Needed to add one."), "kind": one_of(&["dock", "call"], "Docking or port call."),
        "place": text(120, "Port or yard."), "start_on": day("First day."), "end_on": day("Last day."),
    });
    let job = json!({
        "id": id("Job id from jobs."), "rev": rev, "vendor": text(120, "Company that comes to do it."), "visit_on": or_null(day("Day it comes.")),
        "visit_days": or_null(id("Days it stays.")), "visit_ok": flag("The visit is confirmed."), "start_on": or_null(day("First due day of this job.")),
        "last_on": or_null(day("Day it was last done before records began.")), "last_hours": or_null(number("Running hours at that time.")),
    });
    let settings = json!({
        "me": text(60, "Name of the person using the plugin."), "approve_moves": flag("A new date waits for approval."),
        "max_moves": or_null(json!({ "type": "integer", "minimum": 0, "maximum": 99, "description": "How often a job can be moved, null for no limit." })),
        "currency": text(3, "Such as USD."), "notify": flag("Notify once a day."), "notify_at": text(5, "HH:MM."),
    });
    let row = object(json!({
        "path": array(json!({ "type": "string", "maxLength": 120 }), 1, 8, "Names of the parts from the top down. Missing ones are added."), "name": text(120, "What is done."), "intervals": intervals(),
        "rank": or_null(id("Rank id from overview.")), "minutes": or_null(id("How long it takes.")), "timing": timing(), "critical": flag("Critical."), "class": flag("For the classification society."),
        "last_on": or_null(day("Day it was last done.")), "code": text(40, "Number or code."), "description": text(4000, "What to do."), "checklist": checklist(), "parts": needs(),
    }), &["path", "name"]);
    json!({
        "vessel": object(vessel, &[]), "part": object(part, &[]), "definition": object(definition, &[]), "shared_part": object(part_fields(), &[]), "stay": object(stay, &[]), "job": object(job, &["id"]),
        "comment": object(json!({ "job": id("Job id from jobs."), "text": text(2000, "The comment.") }), &["job", "text"]), "settings": object(settings, &[]),
        "sheet": object(json!({ "to": { "type": ["integer", "string"], "description": "Vessel id from overview, or `fleet` for shared parts." }, "rows": array(row, 1, 200, "One row for each job.") }), &["to", "rows"]),
        "action": one_of(&[WITH_CARD], "Send only when a call without it answered that approval is needed."),
    })
}

fn apply() -> Value {
    let vessel = object(json!({ "vessel": id("Vessel id from overview."), "make": flag("Add the part when the vessel has none."), "start_on": day("First due day there.") }), &["vessel"]);
    json!({
        "definition": object(json!({ "id": id("Id of a shared definition."), "vessels": array(vessel, 1, 100, "Vessels to add it to. Those that have it keep it.") }), &["id", "vessels"]),
        "copy": object(json!({ "from": id("Vessel id to copy from."), "to": id("Vessel id to copy to."), "parts": array(json!({ "type": "integer" }), 1, 3000, "Part ids of the first vessel. Name the parts below them too."), "start_on": day("First due day of the new jobs.") }), &["from", "to", "parts"]),
        "flags": object(json!({ "part": id("Part id. All parts below it get its critical, class and class code.") }), &["part"]),
        "action": one_of(&[WITH_CARD], "Send only when a call without it answered that approval is needed."),
    })
}

fn export() -> Value {
    let filters = [job_filter(), history_filter(), change_filter()].into_iter().fold(json!({}), with);
    with(filters, json!({
        "what": one_of(&["jobs", "history", "overdue", "hours", "critical", "conditions", "changes", "job"], "`jobs` to `changes`: a table as xlsx, with every row that fits the filters. `job`: one job as a page to print."),
        "id": id("For `job`: job id from jobs."),
        "year": json!({ "type": "integer", "minimum": 1971, "maximum": 2199, "description": "For hours." }),
        "which": one_of(&["open", "late", "all"], "For overdue: not done yet, done late, or both."),
        "condition": one_of(&["good", "fair", "bad"], "For conditions."),
    }))
}

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub input: Value,
    pub reads: bool,
    pub ask: Ask,
}

pub enum Ask {
    Never,
    Always,
    /// Only with this `action`.
    When(&'static str),
}

impl Tool {
    /// Without `ask`, outside the app: there a card cannot be shown, so what always needs one is left out.
    pub fn outside(mut self) -> Option<Tool> {
        match self.ask {
            Ask::Never => {}
            Ask::Always => return None,
            Ask::When(action) => {
                if let Some(props) = self.input["properties"].as_object_mut() {
                    match props.get_mut("action").and_then(|a| a["enum"].as_array_mut()) {
                        Some(some) if some.len() > 1 => some.retain(|a| a != action),
                        _ => drop(props.remove("action")),
                    }
                }
                self.ask = Ask::Never;
            }
        }
        Some(self)
    }

    pub fn json(&self) -> Value {
        let mut out = json!({ "name": format!("{}{}", super::PREFIX, self.name), "description": self.about, "annotations": { "readOnlyHint": self.reads }, "inputSchema": self.input });
        match self.ask {
            Ask::Never => {}
            Ask::Always => {
                out["ask"] = json!(true);
                out["annotations"]["destructiveHint"] = json!(true);
            }
            Ask::When(action) => out["ask"] = json!([action]),
        }
        out
    }
}

pub fn tools() -> Vec<Tool> {
    let tool = |name, about, input: Value, reads, ask| Tool { name, about, input, reads, ask };
    let year = || json!({ "type": "integer", "minimum": 1971, "maximum": 2199, "description": "The year." });
    let read = |name, about, props: Value, need: &[&str]| tool(name, about, object(props, need), true, Ask::Never);
    vec![
        read("overview", "The state of the fleet: vessels with their overdue, critical and moved jobs, finished jobs and new dates waiting for approval, visits of vendors, parts in a poor state, latest comments, and the settings. Gives the ids of vessels, ranks and departments. Start here.", json!({}), &[]),
        read("jobs", "Finds maintenance jobs, the earliest due first. `total` counts all, 100 rows come at once. `days` is how many days are left, negative when overdue; `hours_left` the same in running hours.", paged(job_filter()), &[]),
        read("job", "One job: its definition, checklist, why it is due on that day (`why`), its last 5 records, changes of its date, comments and files.", json!({ "id": id("Job id from jobs.") }), &["id"]),
        read("parts", "The parts of a vessel, or the shared parts of the fleet, as a tree (`parent`), with their state and overdue jobs. With `id`, one part with all its details. Give one of `vessel`, `fleet` or `id`.", paged(json!({
            "vessel": id("Vessel id from overview."), "fleet": flag("true: the shared parts."), "id": id("Part id."), "q": text(200, "Words in the name.") })), &[]),
        read("definitions", "Finds definitions of jobs: what is done, on which part, how often. A shared one makes jobs on many vessels. With `id`, one definition with its jobs and the vessels it can be applied to.", paged(json!({
            "id": id("Definition id."), "fleet": flag("true: only shared ones."), "vessel": id("Vessel id from overview."), "component": id("Part id from parts; parts below it count too."), "q": text(200, "Words in the name, code or part."),
            "rank": id("Rank id from overview."), "dept": id("Department id from overview."), "kind": one_of(&["every", "hours", "yearly", "weekday", "condition", "once", "call", "none"], "Kind of cycle, `none` for those without."),
            "flag": one_of(&["critical", "class", "safety", "env", "approval"], "Only with this mark."), "timing": timing(), "scope": one_of(&["shared", "own"], "`own`: of one vessel only.") })), &[]),
        read("history", "Finished jobs, the newest first, with notes, running hours and how late they were. With `id`, one record with its checklist and files.", paged(with(history_filter(), json!({ "id": id("Record id.") }))), &[]),
        read("running_hours", "Running hours. `vessel`: every counter with its value and daily average. `component`: all readings of one counter. `year`, alone or with `vessel`: hours of each month.", json!({
            "vessel": id("Vessel id from overview."), "component": id("Part id with a counter."), "year": year() }), &[]),
        read("year_plan", "Maintenance of a year by vessel: jobs and cost of each month, dockings and port calls. With `month` and `vessel`, the jobs of that month.", json!({
            "year": year(), "vessel": id("Vessel id from overview."), "month": json!({ "type": "integer", "minimum": 1, "maximum": 12, "description": "Needs `vessel`." }), "team": text(60, "Team name."),
            "rank": id("Rank id from overview."), "flag": one_of(&["critical", "class", "safety", "env", "approval"], "Only jobs with this mark.") }), &["year"]),
        read("changes", "What was changed, when and by whom, the newest first. `ai` marks what an assistant did.", paged(change_filter()), &[]),
        tool("complete", "Records 1 to 50 jobs as done, all or none. The next due day is counted from it. A job that needs approval waits for it. Not possible for a day to come, or while the job waits for approval.", object(json!({
            "rows": array(object(json!({
                "id": id("Job id from jobs."), "done_on": day("Day it was done, not after today."), "done_hours": number("Running hours at that time. Needed when `needs_hours` of the job is true."), "memo": text(4000, "What was found and done."),
                "condition": condition(), "checks": array(json!({ "type": "boolean" }), 0, 100, "One for each step of the checklist, in its order."), "by": text(120, "Who did it."), "cost": number("What it cost."),
            }), &["id", "done_on"]), 1, 50, "One row for each job.") }), &["rows"]), false, Ask::Never),
        tool("reschedule", "Asks for a new date for 1 to 50 jobs, all or none. It waits for approval, or counts at once when the settings need none. Not possible once a job was moved as often as the settings allow. A job counted only in running hours moves to `hours`, any other to `on`.", object(json!({
            "rows": array(object(json!({ "id": id("Job id from jobs."), "on": day("New day, not before today."), "hours": number("New running hours."), "reason": text(500, "Why.") }), &["id", "reason"]), 1, 50, "One row for each job.") }), &["rows"]), false, Ask::Never),
        tool("log_hours", "Writes readings of running hours counters, all or none. A value cannot be below an earlier one or above a later one.", object(json!({
            "rows": array(object(json!({ "component": id("Part id with a counter, from running_hours."), "on": day("Day of the reading, not after today."), "hours": number("What the counter shows.") }), &["component", "on", "hours"]), 1, 200, "One row for each reading.") }), &["rows"]), false, Ask::Never),
        tool("save", "Adds one thing, or changes the fields given. Give exactly one of `vessel`, `part`, `definition`, `shared_part`, `stay`, `job` (visit of a vendor, first or last day), `comment`, `settings` or `sheet` (many jobs with their parts, as read from a maintenance sheet). The user approves changes to a shared definition with 2 or more jobs, turning off approval of new dates, and a new limit of moves.",
            object(save(), &[]), false, Ask::When(WITH_CARD)),
        tool("apply", "Makes jobs on many vessels. Give exactly one of `definition` (a shared definition on vessels), `copy` (parts with their jobs from one vessel to another) or `flags` (marks of a part on all parts below). The user approves it when 20 or more jobs or parts are made or changed.",
            object(apply(), &[]), false, Ask::When(WITH_CARD)),
        tool("decide", "Decides on what waits for approval, both listed in overview: a finished job (`completion`) or a new date (`move`). The user approves it on a card.", object(json!({
            "what": one_of(&["completion", "move"], "What waits."), "ids": array(json!({ "type": "integer" }), 1, 50, "Ids from `approvals` or `moves` of overview. Only `completion` with `approve` takes more than one."),
            "how": one_of(&["approve", "refuse", "other"], "`refuse` sends a finished job back or keeps the old date. `other`: another new date."), "reason": text(500, "Needed to refuse a finished job."),
            "on": day("For `other`."), "hours": number("For `other`, when the job is counted in running hours.") }), &["what", "ids", "how"]), false, Ask::Always),
        tool("undo_completion", "Takes back the latest record of a job (`latest` in history), so its due day is as before. The user approves it on a card.", object(json!({ "id": id("Record id from history.") }), &["id"]), false, Ask::Always),
        tool("delete", "Deletes one thing for good. A vessel goes with its parts, jobs and history; a part or a definition with its jobs, but history stays; a reading with all later ones. The user approves it on a card.", object(json!({
            "what": one_of(&["vessel", "part", "definition", "job", "hours", "stay", "comment", "file"], "What to delete."), "id": id("Its id."),
            "of": object(json!({ "definition": id("Definition id."), "part": id("Part id."), "completion": id("Record id.") }), &[]) , "component": id("For hours: the part with the counter.") }), &["what", "id"]), false, Ask::Always),
        tool("export", "Saves a table as xlsx, or one job as a page to print, to the downloads folder of the user.", object(export(), &["what"]), true, Ask::Never),
        tool("sample", "`load` adds made-up vessels, jobs and history to look around. `clear` removes them, with what the user added to those vessels; the user approves that on a card.", object(json!({ "action": one_of(&["load", "clear"], "What to do.") }), &["action"]), false, Ask::When("clear")),
    ]
}

/// The first thing in a value that does not fit, as a sentence.
pub fn check(v: &Value, schema: &Value, at: &str) -> Out<()> {
    let wrong = |what: String| Err(tell(format!("`{at}` {what}")));
    let types: Vec<&str> = schema["type"].as_array().map_or_else(|| schema["type"].as_str().into_iter().collect(), |a| a.iter().filter_map(Value::as_str).collect());
    let is = |t: &&str| match *t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.as_i64().is_some(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        _ => v.is_null(),
    };
    if !types.iter().any(is) {
        return wrong(format!("must be {}", types.join(" or ")));
    }
    let below = |key: &str| schema[key].as_u64().unwrap_or(0) as usize;
    match v {
        Value::Object(some) => {
            let (none, props) = (Map::new(), schema["properties"].as_object());
            let props = props.unwrap_or(&none);
            let inside = |key: &str| if at == "input" { key.to_string() } else { format!("{at}.{key}") };
            if let Some(key) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| some.get(*k).is_none_or(Value::is_null)) {
                return Err(tell(format!("`{}` is missing", inside(key))));
            }
            for (key, value) in some {
                match props.get(key) {
                    Some(schema) => check(value, schema, &inside(key))?,
                    None => return Err(tell(format!("`{}` is not known. Known: {}", inside(key), props.keys().cloned().collect::<Vec<_>>().join(", ")))),
                }
            }
        }
        Value::Array(some) => {
            if some.len() < below("minItems") || some.len() > below("maxItems") {
                return wrong(format!("must hold {} to {} items", below("minItems"), below("maxItems")));
            }
            some.iter().enumerate().try_for_each(|(i, one)| check(one, &schema["items"], &format!("{at}[{i}]")))?;
        }
        Value::String(text) => {
            if let Some(some) = schema["enum"].as_array().filter(|e| !e.contains(v)) {
                return wrong(format!("must be one of: {}", some.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
            }
            if schema["maxLength"].as_u64().is_some_and(|n| text.chars().count() as u64 > n) {
                return wrong(format!("can hold at most {} characters", schema["maxLength"]));
            }
            if schema["format"] == "date" && (text.len() != 10 || text.parse::<NaiveDate>().is_err()) {
                return wrong("must be a day as YYYY-MM-DD".into());
            }
        }
        Value::Number(n) => {
            let n = n.as_f64().unwrap_or(0.0);
            if schema["minimum"].as_f64().is_some_and(|m| n < m) {
                return wrong(format!("cannot be below {}", schema["minimum"]));
            }
            if schema["maximum"].as_f64().is_some_and(|m| n > m) {
                return wrong(format!("cannot be above {}", schema["maximum"]));
            }
        }
        _ => {}
    }
    Ok(())
}
