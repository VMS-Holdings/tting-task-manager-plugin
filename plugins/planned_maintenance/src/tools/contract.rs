//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools`.
use super::schema::*;
use super::tell;
use crate::rpc::{Out, s};
use serde_json::{Map, Value, json};

/// The end of the name of an action that does the same as the one before it, after a yes of the user.
pub const WITH_CARD: &str = "_with_card";

/// A tool that changes nothing.
pub struct Read {
    pub name: &'static str,
    pub about: &'static str,
    pub props: fn() -> Value,
    pub need: &'static [&'static str],
    /// The methods of the screen it does the work of.
    pub covers: &'static [&'static str],
}

/// A tool that changes one kind of record, one of `acts` at a time.
pub struct Edit {
    pub name: &'static str,
    pub about: &'static str,
    /// The schema of every argument its actions take, by name.
    pub props: fn() -> Value,
    pub acts: &'static [Act],
}

pub struct Act {
    pub name: &'static str,
    pub about: &'static str,
    pub needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// The user approves it on a card.
    pub asks: bool,
    pub covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do, as its card or its answer does.
    pub foretells: &'static [&'static str],
}

const ACT: Act = Act { name: "", about: "", needs: &[], may: &[], asks: false, covers: &[], foretells: &[] };

fn year() -> Value {
    json!({ "type": "integer", "minimum": 1971, "maximum": 2199, "description": "The year." })
}

fn mark() -> Value {
    one_of(&["critical", "class", "safety", "env", "approval"], "Only with this mark.")
}

pub const READS: &[Read] = &[
    Read {
        name: "overview",
        about: "The state of the fleet: vessels with their overdue, critical and moved jobs, finished jobs and new dates waiting for approval, visits of vendors, parts in a poor state, latest comments, the numbers of the last 16 days (`trend`), and the settings. Gives the ids of vessels, ranks and departments. Start here.",
        props: || json!({}),
        need: &[],
        covers: &["state", "overview"],
    },
    Read {
        name: "vessels",
        about: "The vessels, each with its details and the number of its jobs that are overdue, critical, due soon or moved. With `id`, one vessel.",
        props: || json!({ "id": id("Vessel id.") }),
        need: &[],
        covers: &["state", "vessel.get"],
    },
    Read {
        name: "jobs",
        about: "Finds maintenance jobs, the earliest due first. `total` counts all, 100 rows come at once. `days` is how many days are left, negative when overdue; `hours_left` the same in running hours. A job counted only in running hours has no `days` until its meter has a daily average: go by `state` and `hours_left`.",
        props: || paged(job_filter()),
        need: &[],
        covers: &["jobs.list"],
    },
    Read {
        name: "job",
        about: "One job: its definition, checklist, why it is due on that day (`why`), its last 5 records, changes of its date, comments and files.",
        props: || json!({ "id": id("Job id from jobs.") }),
        need: &["id"],
        covers: &["job.get", "move.preview"],
    },
    Read {
        name: "parts",
        about: "The parts of a vessel, or the shared parts of the fleet, as a tree (`parent`), with their state and overdue jobs. With `id`, one part with all its details. Give one of `vessel`, `fleet` or `id`.",
        props: || paged(json!({ "vessel": id("Vessel id from overview."), "fleet": flag("true: the shared parts."), "id": id("Part id."), "q": text(200, "Words in the name.") })),
        need: &[],
        covers: &["parts.tree", "part.get"],
    },
    Read {
        name: "definitions",
        about: "Finds definitions of jobs: what is done, on which part, how often. A shared one makes jobs on many vessels. With `id`, one definition with its jobs and the vessels it can be applied to.",
        props: || paged(json!({
            "id": id("Definition id."), "fleet": flag("true: only shared ones."), "vessel": id("Vessel id from overview."), "component": id("Part id from parts; parts below it count too."), "q": text(200, "Words in the name, code or part."),
            "rank": id("Rank id from overview."), "dept": id("Department id from overview."), "kind": one_of(&["every", "hours", "yearly", "weekday", "condition", "once", "call", "none"], "Kind of cycle, `none` for those without."),
            "flag": mark(), "timing": timing(), "scope": one_of(&["shared", "own"], "`own`: of one vessel only."),
        })),
        need: &[],
        covers: &["defs.list", "def.get"],
    },
    Read {
        name: "history",
        about: "Finished jobs, the newest first, with notes, running hours and how late they were. With `id`, one record with its checklist and files.",
        props: || paged(with(history_filter(), json!({ "id": id("Record id.") }))),
        need: &[],
        covers: &["history.list", "completion.get"],
    },
    Read {
        name: "running_hours",
        about: "Running hours. `vessel`: every counter with its value and daily average. `component`: all readings of one counter. `year`, alone or with `vessel`: hours of each month.",
        props: || json!({ "vessel": id("Vessel id from overview."), "component": id("Part id with a counter."), "year": year() }),
        need: &[],
        covers: &["hours.list", "hours.get", "hours.monthly"],
    },
    Read {
        name: "year_plan",
        about: "Maintenance of a year by vessel: jobs and cost of each month, dockings and port calls. With `month` and `vessel`, the jobs of that month.",
        props: || json!({
            "year": year(), "vessel": id("Vessel id from overview."), "month": json!({ "type": "integer", "minimum": 1, "maximum": 12, "description": "Needs `vessel`." }), "team": text(60, "Team name."),
            "rank": id("Rank id from overview."), "flag": mark(),
        }),
        need: &["year"],
        covers: &["plan.year", "plan.month"],
    },
    Read {
        name: "stays",
        about: "The dockings and port calls of the vessels, past and to come.",
        props: || paged(json!({ "vessel": id("Vessel id from overview.") })),
        need: &[],
        covers: &["stay.list"],
    },
    Read {
        name: "comments",
        about: "The comments on jobs, with who wrote them and when.",
        props: || paged(json!({ "vessel": id("Vessel id from overview."), "component": id("Part id from parts; parts below it count too.") })),
        need: &[],
        covers: &["comments.list"],
    },
    Read {
        name: "reports",
        about: "`overdue`: jobs not done yet and jobs done late, with the reason of the last move. `critical`: the critical parts with their jobs. `conditions`: the parts in a poor state, or with `condition` those in that state.",
        props: || paged(json!({
            "what": one_of(&["overdue", "critical", "conditions"], "Which report."), "vessel": id("Vessel id from overview."), "from": day("For overdue: first day."), "to": day("For overdue: last day."),
            "which": one_of(&["open", "late", "all"], "For overdue: not done yet, done late, or both."), "condition": one_of(&["good", "fair", "bad"], "For conditions."),
        })),
        need: &["what"],
        covers: &["report.overdue", "report.critical", "report.conditions"],
    },
    Read {
        name: "changes",
        about: "What was changed, when and by whom, the newest first. `ai` marks what an assistant did.",
        props: || paged(change_filter()),
        need: &[],
        covers: &["changes.list"],
    },
    Read {
        name: "settings",
        about: "The settings, the ranks and the departments. `used` marks a rank that a definition has.",
        props: || json!({}),
        need: &[],
        covers: &["state"],
    },
    Read {
        name: "export",
        about: "Saves a table as xlsx, or one job as a page to print, to the downloads folder of the user.",
        props: || {
            let filters = [job_filter(), history_filter(), change_filter()].into_iter().fold(json!({}), with);
            with(filters, json!({
                "what": one_of(&["jobs", "history", "overdue", "hours", "critical", "conditions", "changes", "job"], "`jobs` to `changes`: a table as xlsx, with every row that fits the filters. `job`: one job as a page to print."),
                "id": id("For `job`: job id from jobs."),
                "year": year(), "which": one_of(&["open", "late", "all"], "For overdue: not done yet, done late, or both."), "condition": one_of(&["good", "fair", "bad"], "For conditions."),
            }))
        },
        need: &["what"],
        covers: &["export", "print"],
    },
];

const VESSEL: &[&str] = &["name", "no", "team", "kind", "budget"];
const UPDATE_PART: &[&str] = &["rev", "name", "parent", "critical", "class", "class_code", "counter", "location", "maker", "serial", "condition", "condition_on", "fleet_id"];
pub const NOT_SHARED: [&str; 6] = ["location", "maker", "serial", "condition", "condition_on", "fleet_id"];
const UPDATE_DEF: &[&str] = &[
    "rev", "component", "name", "rank", "by", "timing", "start_on", "warn_n", "warn_unit", "code", "staff", "minutes", "cost", "description", "checklist", "parts", "intervals", "flags",
];
const SETTINGS: &[&str] = &["me", "approve_moves", "max_moves", "currency", "notify", "notify_at"];

fn rev() -> Value {
    id("`rev` it had when you read it. When it changed since, nothing is saved.")
}

fn rows(fields: Value, need: &[&str], most: usize, about: &str) -> Value {
    json!({ "rows": array(object(fields, need), 1, most, about) })
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: "edit_vessel",
        about: "Changes the vessels.",
        props: || json!({
            "id": id("Vessel id from overview."), "rev": rev(), "name": text(120, "Name."), "no": id("Place in the list."), "team": text(60, "Team."),
            "kind": one_of(&["container", "bulk", "tanker", "general", "gas", "car", "passenger", "other"], "Kind of ship."),
            "budget": or_null(number("Most the maintenance of a month may cost.")),
        }),
        acts: &[
            Act { name: "add", about: "Adds one.", needs: &["name"], may: VESSEL, covers: &["vessel.save"], ..ACT },
            Act { name: "update", about: UPDATE, needs: &["id"], may: &["rev", "name", "no", "team", "kind", "budget"], covers: &["vessel.save"], ..ACT },
            Act { name: "delete", about: "Deletes one for good, with its parts, jobs and history.", needs: &["id"], asks: true, covers: &["vessel.delete"], foretells: &["delete.preview"], ..ACT },
        ],
    },
    Edit {
        name: "edit_part",
        about: "Changes the parts of vessels and the shared parts of the fleet.",
        props: || json!({
            "id": id("Part id from parts."), "rev": rev(), "vessel": id("Vessel id from overview."),
            "parent": or_null(id("Part it belongs to, null for the top.")), "before": id("Part beside it to put it before. Left out: the last."),
            "name": text(120, "Name."), "critical": flag("Critical equipment. Counts for all jobs on it."), "class": flag("Watched by the classification society. Counts for all jobs on it."),
            "class_code": text(60, "Code of the classification society."), "counter": flag("It has its own running hours counter."),
            "location": text(120, "Where it is on board."), "maker": text(120, "Maker."), "serial": text(120, "Serial number."),
            "condition": condition(), "condition_on": day("Day the state was seen."), "fleet_id": or_null(id("Shared part it stands for.")),
            "from": id("Vessel id to copy from."), "to": id("Vessel id to copy to."),
            "parts": array(json!({ "type": "integer" }), 1, 3000, "Part ids of the first vessel. Name the parts below them too."), "start_on": day("First due day of the new jobs."),
        }),
        acts: &[
            Act {
                name: "add",
                about: "Adds one to a vessel.",
                needs: &["vessel", "name"],
                may: &["parent", "critical", "class", "class_code", "counter", "location", "maker", "serial", "condition", "condition_on", "fleet_id"],
                covers: &["part.save"],
                ..ACT
            },
            Act { name: "add_shared", about: "Adds one to the shared parts of the fleet.", needs: &["name"], may: &["parent", "critical", "class", "class_code", "counter"], covers: &["part.save"], ..ACT },
            Act { name: "update", about: UPDATE, needs: &["id"], may: UPDATE_PART, covers: &["part.save"], ..ACT },
            Act { name: "move", about: "Changes its place in the tree: below `parent`, before `before`. Without `parent` it stays below the same part.", needs: &["id"], may: &["parent", "before"], covers: &["part.move"], ..ACT },
            Act { name: "spread_marks", about: "Gives all parts below it its critical, class and class code.", needs: &["id"], covers: &["part.flags"], foretells: &["flags.preview"], ..ACT },
            Act { name: "spread_marks_with_card", about: "The same for 20 or more parts.", needs: &["id"], asks: true, covers: &["part.flags"], foretells: &["flags.preview"], ..ACT },
            Act { name: "copy", about: "Copies parts with their jobs from one vessel to another.", needs: &["from", "to", "parts"], may: &["start_on"], covers: &["copy.parts"], foretells: &["copy.preview"], ..ACT },
            Act { name: "copy_with_card", about: "The same when it makes 20 or more parts or jobs.", needs: &["from", "to", "parts"], may: &["start_on"], asks: true, covers: &["copy.parts"], foretells: &["copy.preview"] },
            Act { name: "delete", about: "Deletes one for good, with the parts below it and their jobs. History stays.", needs: &["id"], asks: true, covers: &["part.delete"], foretells: &["delete.preview"], ..ACT },
        ],
    },
    Edit {
        name: "edit_definition",
        about: "Changes the definitions of jobs. On a part of a vessel the job is made at once. On a shared part, use `apply` afterwards.",
        props: || {
            let vessel = object(json!({ "vessel": id("Vessel id from overview."), "make": flag("Add the part when the vessel has none."), "start_on": day("First due day there.") }), &["vessel"]);
            let row = object(json!({
                "path": array(json!({ "type": "string", "maxLength": 120 }), 1, 8, "Names of the parts from the top down. Missing ones are added."), "name": text(120, "What is done."), "intervals": intervals(),
                "rank": or_null(id("Rank id from overview.")), "minutes": or_null(id("How long it takes.")), "timing": timing(), "critical": flag("Critical."), "class": flag("For the classification society."),
                "last_on": or_null(day("Day it was last done.")), "code": text(40, "Number or code."), "description": text(4000, "What to do."), "checklist": checklist(), "parts": needs(),
            }), &["path", "name"]);
            json!({
                "id": id("Definition id from definitions."), "rev": rev(), "component": id("Part id."),
                "name": text(120, "What is done."), "rank": or_null(id("Rank id from overview.")), "by": one_of(&["crew", "vendor"], "Who does it."), "timing": timing(),
                "start_on": or_null(day("First due day.")), "warn_n": number("How long before the due day it counts as due soon."), "warn_unit": one_of(&["day", "week", "month", "hour"], "Unit of warn_n; `hour` is running hours."),
                "code": text(40, "Number or code."), "staff": or_null(id("People needed.")), "minutes": json!({ "type": "integer", "minimum": 0, "maximum": 60000, "description": "How long it takes." }),
                "cost": or_null(number("What it costs once.")), "description": text(4000, "What to do."), "checklist": checklist(), "parts": needs(), "intervals": intervals(),
                "flags": object(json!({ "critical": flag("Critical."), "class": flag("For the classification society."), "safety": flag("Safety."), "env": flag("Environment."), "approval": flag("Done only once approved.") }), &[]),
                "vessels": array(vessel, 1, 100, "Vessels to add it to. Those that have it keep it."),
                "to": { "type": ["integer", "string"], "description": "Vessel id from overview, or `fleet` for shared parts." }, "rows": array(row, 1, 200, "One row for each job."),
            })
        },
        acts: &[
            Act {
                name: "add",
                about: "Adds one.",
                needs: &["component", "name"],
                may: &["rank", "by", "timing", "start_on", "warn_n", "warn_unit", "code", "staff", "minutes", "cost", "description", "checklist", "parts", "intervals", "flags"],
                covers: &["def.save"],
                ..ACT
            },
            Act { name: "update", about: UPDATE, needs: &["id"], may: UPDATE_DEF, covers: &["def.save"], ..ACT },
            Act { name: "update_with_card", about: "The same for a shared one with 2 or more jobs.", needs: &["id"], may: UPDATE_DEF, asks: true, covers: &["def.save"], ..ACT },
            Act { name: "apply", about: "Puts a shared one on vessels, which makes the jobs there.", needs: &["id", "vessels"], covers: &["def.apply"], foretells: &["apply.preview"], ..ACT },
            Act { name: "apply_with_card", about: "The same when it makes 20 or more jobs and parts.", needs: &["id", "vessels"], asks: true, covers: &["def.apply"], foretells: &["apply.preview"], ..ACT },
            Act { name: "add_sheet", about: "Adds many at once, as read from a maintenance sheet, with the parts that are missing.", needs: &["to", "rows"], covers: &["sheet.save"], ..ACT },
            Act { name: "delete", about: "Deletes one for good, with its jobs. History stays.", needs: &["id"], asks: true, covers: &["def.delete"], foretells: &["delete.preview"], ..ACT },
        ],
    },
    Edit {
        name: "edit_job",
        about: "Changes what a job has of its own: the visit of a vendor, its first and last day. What is done and how often is in its definition, which also makes the job.",
        props: || json!({
            "id": id("Job id from jobs."), "rev": rev(), "vendor": text(120, "Company that comes to do it."), "visit_on": or_null(day("Day it comes.")),
            "visit_days": or_null(id("Days it stays.")), "visit_ok": flag("The visit is confirmed."), "start_on": or_null(day("First due day of this job.")),
            "last_on": or_null(day("Day it was last done before records began.")), "last_hours": or_null(number("Running hours at that time.")),
        }),
        acts: &[
            Act { name: "update", about: UPDATE, needs: &["id"], may: &["rev", "vendor", "visit_on", "visit_days", "visit_ok", "start_on", "last_on", "last_hours"], covers: &["job.save"], ..ACT },
            Act { name: "delete", about: "Deletes one for good. History stays.", needs: &["id"], asks: true, covers: &["job.delete"], ..ACT },
        ],
    },
    Edit {
        name: "edit_completion",
        about: "Changes the records of finished jobs. Not possible for a day to come.",
        props: || with(
            rows(json!({
                "id": id("Job id from jobs."), "done_on": day("Day it was done, not after today."), "done_hours": number("Running hours at that time. Needed when `needs_hours` of the job is true."), "memo": text(4000, "What was found and done."),
                "condition": condition(), "checks": array(json!({ "type": "boolean" }), 0, 100, "One for each step of the checklist, in its order."), "by": text(120, "Who did it."), "cost": number("What it cost."),
            }), &["id", "done_on"], 50, "One row for each job."),
            json!({
                "id": id("Record id from history."), "ids": array(json!({ "type": "integer" }), 1, 50, "Record ids from `approvals` of overview."), "rev": rev(), "reason": text(500, "Why it is sent back."),
                "done_on": day("Day it was done. Only of the latest record of a job."), "done_hours": number("Running hours at that time. Only of the latest record of a job."), "memo": text(4000, "What was found and done."),
                "condition": condition(), "by": text(60, "Who did it."), "cost": or_null(number("What it cost.")),
            }),
        ),
        acts: &[
            Act {
                name: "add",
                about: "Records 1 to 50 jobs as done, all or none. The next due day is counted from it. A job that needs approval waits for it. Not possible while the job waits for approval.",
                needs: &["rows"],
                covers: &["complete"],
                foretells: &["complete.preview"],
                ..ACT
            },
            Act { name: "update", about: UPDATE, needs: &["id"], may: &["rev", "done_on", "done_hours", "memo", "condition", "by", "cost"], covers: &["completion.edit"], ..ACT },
            Act { name: "approve", about: "Approves 1 to 50 that wait for approval, listed in overview.", needs: &["ids"], asks: true, covers: &["completion.approve"], ..ACT },
            Act { name: "send_back", about: "Sends one that waits for approval back.", needs: &["id", "reason"], asks: true, covers: &["completion.back"], ..ACT },
            Act { name: "undo", about: "Takes back the latest record of a job (`latest` in history), so its due day is as before.", needs: &["id"], asks: true, covers: &["completion.undo"], ..ACT },
        ],
    },
    Edit {
        name: "edit_move",
        about: "Asks for a new date for a job, and decides on it.",
        props: || with(
            rows(json!({ "id": id("Job id from jobs."), "on": day("New day, not before today."), "hours": number("New running hours."), "reason": text(500, "Why.") }), &["id", "reason"], 50, "One row for each job."),
            json!({ "id": id("Id from `moves` of overview."), "on": day("Another new day."), "hours": number("The same when the job is counted in running hours.") }),
        ),
        acts: &[
            Act {
                name: "request",
                about: "Asks for a new date for 1 to 50 jobs, all or none. It waits for approval, or counts at once when the settings need none. Not possible once a job was moved as often as the settings allow. A job counted only in running hours moves to `hours`, any other to `on`.",
                needs: &["rows"],
                covers: &["move.ask"],
                ..ACT
            },
            Act { name: "approve", about: "Lets the new date count.", needs: &["id"], asks: true, covers: &["move.decide"], ..ACT },
            Act { name: "refuse", about: "Keeps the old date.", needs: &["id"], asks: true, covers: &["move.decide"], ..ACT },
            Act { name: "set_other", about: "Sets another new date: give either `on` or `hours`.", needs: &["id"], may: &["on", "hours"], asks: true, covers: &["move.decide"], ..ACT },
        ],
    },
    Edit {
        name: "edit_hours",
        about: "Changes the readings of running hours counters.",
        props: || with(
            rows(json!({ "component": id("Part id with a counter, from running_hours."), "on": day("Day of the reading, not after today."), "hours": number("What the counter shows.") }), &["component", "on", "hours"], 200, "One row for each reading."),
            json!({ "id": id("Reading id from running_hours with `component`."), "component": id("The part with the counter.") }),
        ),
        acts: &[
            Act { name: "add", about: "Writes 1 to 200 readings, all or none. A value cannot be below an earlier one or above a later one.", needs: &["rows"], covers: &["hours.save"], foretells: &["hours.check"], ..ACT },
            Act { name: "delete", about: "Deletes one for good, with all later ones.", needs: &["id", "component"], asks: true, covers: &["hours.delete"], foretells: &["delete.preview"], ..ACT },
        ],
    },
    Edit {
        name: "edit_stay",
        about: "Changes the dockings and port calls.",
        props: || json!({
            "id": id("Stay id from stays."), "vessel": id("Vessel id from overview."), "kind": one_of(&["dock", "call"], "Docking or port call."),
            "place": text(120, "Port or yard."), "start_on": day("First day."), "end_on": day("Last day."),
        }),
        acts: &[
            Act { name: "add", about: "Adds one.", needs: &["vessel", "kind", "start_on", "end_on"], may: &["place"], covers: &["stay.save"], ..ACT },
            Act { name: "update", about: "Changes one. Only the fields given change.", needs: &["id"], may: &["vessel", "kind", "place", "start_on", "end_on"], covers: &["stay.save"], ..ACT },
            Act { name: "delete", about: "Deletes one for good.", needs: &["id"], asks: true, covers: &["stay.delete"], ..ACT },
        ],
    },
    Edit {
        name: "edit_comment",
        about: "Changes the comments on jobs.",
        props: || json!({ "id": id("Comment id from comments or job."), "job": id("Job id from jobs."), "text": text(2000, "The comment.") }),
        acts: &[
            Act { name: "add", about: "Adds one.", needs: &["job", "text"], covers: &["comment.add"], ..ACT },
            Act { name: "delete", about: "Deletes one for good.", needs: &["id"], asks: true, covers: &["comment.delete"], ..ACT },
        ],
    },
    Edit {
        name: "edit_file",
        about: "Changes the files attached to parts, definitions and records. The user attaches them on the screen.",
        props: || json!({ "id": id("File id from `files_list`."), "definition": id("Definition it belongs to."), "part": id("Part it belongs to."), "completion": id("Record it belongs to.") }),
        acts: &[Act { name: "delete", about: "Deletes one for good. Give also the one of `definition`, `part` or `completion` it belongs to.", needs: &["id"], may: &["definition", "part", "completion"], asks: true, covers: &["file.delete"], ..ACT }],
    },
    Edit {
        name: "edit_rank",
        about: "Changes the ranks of the crew that jobs are given to.",
        props: || json!({ "id": id("Rank id from settings."), "name": text(60, "Name."), "abbr": text(6, "Short form, such as 1E."), "dept": id("Department id from settings.") }),
        acts: &[
            Act { name: "add", about: "Adds one.", needs: &["name"], may: &["abbr", "dept"], covers: &["ranks.save"], ..ACT },
            Act { name: "update", about: "Changes one. Only the fields given change.", needs: &["id"], may: &["name", "abbr", "dept"], covers: &["ranks.save"], ..ACT },
            Act { name: "delete", about: "Deletes one for good. Not possible while a definition has it.", needs: &["id"], asks: true, covers: &["ranks.save"], ..ACT },
        ],
    },
    Edit {
        name: "edit_department",
        about: "Changes the departments that ranks belong to.",
        props: || json!({ "id": id("Department id from settings."), "name": text(60, "Name.") }),
        acts: &[
            Act { name: "add", about: "Adds one.", needs: &["name"], covers: &["depts.save"], ..ACT },
            Act { name: "update", about: "Changes the name of one.", needs: &["id", "name"], covers: &["depts.save"], ..ACT },
            Act { name: "delete", about: "Deletes one for good. Not possible while a rank belongs to it.", needs: &["id"], asks: true, covers: &["depts.save"], ..ACT },
        ],
    },
    Edit {
        name: "edit_settings",
        about: "Changes the settings.",
        props: || json!({
            "me": text(60, "Name of the person using the plugin."), "approve_moves": flag("A new date waits for approval."),
            "max_moves": or_null(json!({ "type": "integer", "minimum": 0, "maximum": 99, "description": "How often a job can be moved, null for no limit." })),
            "currency": text(3, "Such as USD."), "notify": flag("Notify once a day."), "notify_at": text(5, "HH:MM."),
        }),
        acts: &[
            Act { name: "update", about: "Only the fields given change.", may: SETTINGS, covers: &["settings.save"], ..ACT },
            Act { name: "update_with_card", about: "The same for turning off approval of new dates and for a new limit of moves.", may: SETTINGS, asks: true, covers: &["settings.save"], ..ACT },
        ],
    },
    Edit {
        name: "sample",
        about: "Made-up vessels, jobs and history to look around.",
        props: || json!({}),
        acts: &[
            Act { name: "load", about: "Adds them.", covers: &["sample.load"], ..ACT },
            Act { name: "clear", about: "Removes them, with what the user added to those vessels.", asks: true, covers: &["sample.clear"], foretells: &["sample.preview"], ..ACT },
        ],
    },
];

const UPDATE: &str = "Changes one. Only the fields given change. With a `rev`, nothing is saved when it changed since.";

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen and the widget ask it every few seconds to see whether something changed."),
    ("view.save", "Keeps which tab and filters the person had open on the screen."),
    ("notice.check", "The plugin itself asks it, to send the notice of the day."),
    ("due.preview", "Shows the next days under a cycle while the person is still typing it. Once it is saved, planned_maintenance_job tells the day and why."),
    ("read.log", "Has a model read a work log the person pasted, for the person to look over. The assistant reads the text itself."),
    ("log.save", "Saves the rows of a work log the person looked over. They are finished jobs and running hours, and each of these has a tool of its own."),
    ("read.sheet", "Has a model read a maintenance sheet the person pasted or dropped, for the person to look over. The assistant reads the text itself."),
    ("sheet.undo", "Takes back a sheet right after the person added it on the screen. The assistant deletes a record with the tool for its kind."),
    ("read.order", "Asks a model what to do first. The assistant has the same jobs from planned_maintenance_jobs and orders them itself."),
    ("read.summary", "Asks a model to sum up the history. The assistant has the same records from planned_maintenance_history and sums them up itself."),
    ("read.checklist", "Asks a model for a checklist from a description. The assistant writes one itself and saves it with planned_maintenance_edit_definition."),
    ("file.add", "Takes in files the person dropped in the window. The plugin can open no file outside its own folder, so a tool has none to give it."),
    ("file.get", "Saves a copy of an attached file to the downloads. The plugin hands no stored file to the assistant: the person saves it on the screen."),
    ("file.put", "The same for files the person picked, which the screen sends as bytes."),
    ("stay.restore", "Takes back a deletion right after the click on the screen. The assistant adds it again with planned_maintenance_edit_stay."),
    ("comment.restore", "The same for a comment. The assistant adds it again with planned_maintenance_edit_comment."),
    ("file.restore", "The same for a file, within a day. A file the assistant deletes was approved on a card."),
];

/// The table, the tools that read it, the ones that change it, and why there are none.
const DATA: &[(&str, &[&str], &[&str], &str)] = &[
    ("vessels", &["vessels", "overview"], &["edit_vessel", "sample"], ""),
    ("components", &["parts"], &["edit_part", "edit_definition", "edit_vessel", "edit_completion", "sample"], ""),
    ("conditions", &["parts", "reports"], &["edit_part", "edit_completion", "sample"], ""),
    ("definitions", &["definitions", "job"], &["edit_definition", "edit_part", "edit_vessel", "sample"], ""),
    ("jobs", &["jobs", "job", "year_plan"], &["edit_job", "edit_definition", "edit_part", "edit_completion", "edit_move", "edit_vessel", "sample"], ""),
    ("moves", &["overview", "job"], &["edit_move", "sample"], ""),
    ("completions", &["history", "job"], &["edit_completion", "edit_vessel", "sample"], ""),
    ("readings", &["running_hours"], &["edit_hours", "edit_completion", "edit_part", "edit_vessel", "sample"], ""),
    ("stays", &["stays", "year_plan"], &["edit_stay", "edit_vessel", "sample"], ""),
    ("comments", &["comments", "job"], &["edit_comment", "edit_job", "edit_vessel", "sample"], ""),
    ("files", &["parts", "job", "history"], &["edit_file"], ""),
    ("ranks", &["settings", "overview"], &["edit_rank"], ""),
    ("depts", &["settings", "overview"], &["edit_department"], ""),
    ("settings", &["settings", "overview"], &["edit_settings"], ""),
    ("changes", &["changes"], &[], "Written by the plugin itself with every change, so that everyone can see who did what. The person cannot change it either."),
    ("daily", &["overview"], &[], "Counted by the plugin itself once a day, to compare with the days before."),
];

pub fn full(name: &str) -> String {
    format!("{}{name}", super::PREFIX)
}

impl Read {
    fn json(&self) -> Value {
        json!({ "name": full(self.name), "description": self.about, "annotations": { "readOnlyHint": true }, "inputSchema": object((self.props)(), self.need), "covers": self.covers })
    }
}

impl Edit {
    /// Nothing when none of its actions can be used outside the app, where no card can be shown.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !(outside && a.asks)).collect();
        if acts.is_empty() {
            return None;
        }
        let list = |keys: &[&str]| keys.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", list(a.needs)) };
            format!("`{}`: {}{needs}{}", a.name, a.about, if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut about = format!("{} {}", self.about, acts.iter().map(line).collect::<Vec<_>>().join(" "));
        if !outside && acts.iter().any(|a| a.name.ends_with(WITH_CARD)) {
            about += " Use an action that ends in `_with_card` only when the one without it answered that approval is needed.";
        }
        let mut props = Map::from_iter([("action".to_string(), one_of(&acts.iter().map(|a| a.name).collect::<Vec<_>>(), "What to do."))]);
        let taken = |key: &str| acts.iter().any(|a| a.needs.contains(&key) || a.may.contains(&key));
        if let Value::Object(all) = (self.props)() {
            props.extend(all.into_iter().filter(|(k, _)| taken(k)));
        }
        let asks: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut covers: Vec<&str> = acts.iter().flat_map(|a| a.covers.iter().chain(a.foretells)).copied().collect();
        covers.sort_unstable();
        covers.dedup();
        let mut out = json!({ "name": full(self.name), "description": about, "annotations": { "readOnlyHint": false }, "inputSchema": object(Value::Object(props), &["action"]), "covers": covers });
        if !asks.is_empty() {
            out["ask"] = json!(asks);
            out["annotations"]["destructiveHint"] = json!(true);
        }
        Some(out)
    }

    /// What one of its actions takes.
    fn takes(&self, act: &Act) -> Value {
        let all = (self.props)();
        let taken = act.needs.iter().chain(act.may).map(|k| (k.to_string(), all[*k].clone()));
        let props = Map::from_iter(taken.chain([("action".to_string(), text(40, "What to do."))]));
        object(Value::Object(props), act.needs)
    }

    /// The action asked for, once the call has everything it needs and nothing it does not take.
    pub fn act(&self, args: &Value) -> Out<&'static Act> {
        let name = s(args, "action");
        let Some(act) = self.acts.iter().find(|a| a.name == name) else {
            return Err(tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))));
        };
        check(args, &self.takes(act), "input")?;
        Ok(act)
    }
}

/// The arguments without each null the schema gives no meaning: some assistants send every argument there is.
pub fn meant(name: &str, args: &Value) -> Value {
    let edit = || EDITS.iter().find(|t| t.name == name).and_then(|t| Some(t.takes(t.acts.iter().find(|a| args["action"] == a.name)?)));
    let schema = READS.iter().find(|t| t.name == name).map(|t| object((t.props)(), t.need)).or_else(edit);
    schema.map_or_else(|| args.clone(), |schema| without_null(&schema, args))
}

fn without_null(schema: &Value, v: &Value) -> Value {
    match v {
        Value::Object(some) => {
            let of = |k: &str| &schema["properties"][k];
            let kept = some.iter().filter(|(k, v)| !v.is_null() || of(k)["type"].as_array().is_some_and(|t| t.contains(&json!("null"))));
            kept.map(|(k, v)| (k.clone(), without_null(of(k), v))).collect::<Map<_, _>>().into()
        }
        Value::Array(some) => some.iter().map(|v| without_null(&schema["items"], v)).collect(),
        other => other.clone(),
    }
}

/// Refuses a filter this call does nothing with: the assistant would take the whole list for the filtered one.
pub fn used(tool: &str, args: &Value) -> Out<()> {
    let has = |key: &str| !(args[key].is_null() || args[key] == false || args[key] == "");
    let what = s(args, "what");
    let keys = |props: Value| props.as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect::<Vec<_>>();
    let some = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect::<Vec<_>>();
    let (by, takes) = match (tool, what.as_str()) {
        ("export" | "reports", "overdue") => ("what", some(&["vessel", "from", "to", "which"])),
        ("export" | "reports", "critical") => ("what", some(&["vessel"])),
        ("export" | "reports", "conditions") => ("what", some(&["vessel", "condition"])),
        ("export", "jobs") => ("what", keys(job_filter())),
        ("export", "history") => ("what", keys(history_filter())),
        ("export", "changes") => ("what", keys(change_filter())),
        ("export", "hours") => ("what", some(&["vessel", "year"])),
        ("export", _) => ("what", some(&["id"])),
        ("parts" | "definitions" | "history", _) if has("id") => ("id", vec![]),
        ("running_hours", _) if has("component") => ("component", vec![]),
        ("year_plan", _) if has("month") => ("month", some(&["year", "vessel", "rank", "flag"])),
        _ => ("", vec![]),
    };
    let of = if by == "what" { format!("`what`: `{what}`") } else { format!("`{by}`") };
    let given = args.as_object().into_iter().flatten().map(|(k, _)| k.as_str());
    let idle = |k: &&str| !by.is_empty() && *k != by && has(k) && !["limit", "offset"].contains(k) && !takes.iter().any(|t| t == k);
    if let Some(key) = given.filter(|k| idle(k)).min() {
        let takes = if takes.is_empty() { String::new() } else { format!(" It takes `{}`.", takes.join("`, `")) };
        return Err(tell(format!("`{key}` does nothing with {of}.{takes} Nothing was done.")));
    }
    let (tab, state) = (s(args, "tab"), s(args, "state"));
    let within: &[&str] = if tab == "active" { &["overdue", "soon", "waiting"] } else { &["planned", "none"] };
    if !tab.is_empty() && !state.is_empty() && !within.contains(&state.as_str()) {
        return Err(tell(format!("`tab`: `{tab}` holds no job with `state`: `{state}`. Give one of the two. Nothing was done.")));
    }
    Ok(())
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = READS.iter().map(Read::json).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let mut asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    asks.sort_unstable();
    asks.dedup();
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let names = |some: &[&str]| some.iter().map(|n| full(n)).collect::<Vec<_>>();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": names(reads), "changes": names(changes), "why": why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}
