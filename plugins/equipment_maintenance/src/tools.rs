//! What an assistant can do here: the same functions as the screen, by `app::read` and `app::write`. Times come and go as local text,
//! since a model cannot count milliseconds. What cannot be taken back, or changes many things at once, shows a card first.
use crate::{app, args};
use crate::common::{Cx, day, id, ids, local, moment, number, start_of, units, QTY};
use chrono::{NaiveDateTime, NaiveTime};
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Table, db, now_ms};

const MOST: usize = 100;
const MOST_READINGS: usize = 1000;
/// Records named on a card.
const NAMED: usize = 6;

const OVERVIEW: &str = "equipment_maintenance_overview";
const REQUESTS: &str = "equipment_maintenance_requests";
const WORKS: &str = "equipment_maintenance_works";
const ASSETS: &str = "equipment_maintenance_assets";
const PARTS: &str = "equipment_maintenance_parts";
const ORDERS: &str = "equipment_maintenance_orders";
const METERS: &str = "equipment_maintenance_meters";
const READINGS: &str = "equipment_maintenance_readings";
const ALERTS: &str = "equipment_maintenance_alerts";
const LISTS: &str = "equipment_maintenance_lists";
const CAUSE_LIST: &str = "equipment_maintenance_cause_list";
const VIEWS: &str = "equipment_maintenance_views";
const FORECAST: &str = "equipment_maintenance_forecast";
const REPORT: &str = "equipment_maintenance_report";
const DUE_DATES: &str = "equipment_maintenance_due_dates";
const MONTH_PURCHASES: &str = "equipment_maintenance_month_purchases";
const EXPORT: &str = "equipment_maintenance_export";

const EDIT_REQUEST: &str = "equipment_maintenance_edit_request";
const EDIT_WORK: &str = "equipment_maintenance_edit_work";
const EDIT_COMMENT: &str = "equipment_maintenance_edit_comment";
const EDIT_CAUSE: &str = "equipment_maintenance_edit_cause";
const EDIT_ASSET: &str = "equipment_maintenance_edit_asset";
const EDIT_PART: &str = "equipment_maintenance_edit_part";
const EDIT_ORDER: &str = "equipment_maintenance_edit_order";
const EDIT_METER: &str = "equipment_maintenance_edit_meter";
const EDIT_READING: &str = "equipment_maintenance_edit_reading";
const EDIT_RULE: &str = "equipment_maintenance_edit_rule";
const REVIEW_ALERT: &str = "equipment_maintenance_review_alert";
const IMPORT: &str = "equipment_maintenance_import_rows";
const EDIT_LIST: &str = "equipment_maintenance_edit_list";
const EDIT_CAUSE_LIST: &str = "equipment_maintenance_edit_cause_list";
const EDIT_VIEW: &str = "equipment_maintenance_edit_view";
const SETTINGS: &str = "equipment_maintenance_settings";
const SAMPLE: &str = "equipment_maintenance_sample";

/// The tools other plugins may call by name.
pub const GIVES: &[&str] = &[DUE_DATES, MONTH_PURCHASES];

const RECORDS: &[&str] = &[REQUESTS, WORKS, ASSETS, PARTS, ORDERS, METERS, ALERTS];
const ROWS: &str = "Counted by the plugin itself, so that a number is never given twice.";
const TOLD: &str = "Which notices the person already got, so that one thing is told once.";
const FILES: &str = "A file is copied from the person's computer, which no tool can reach. It goes with the record it belongs to.";

/// Every table, and how the assistant gets at it.
pub const DATA: &[Table] = &[
    Table { name: "settings", reads: &[OVERVIEW], changes: &[SETTINGS], why: "" },
    Table { name: "numbers", reads: &[], changes: &[], why: ROWS },
    Table { name: "names", reads: &[LISTS, OVERVIEW], changes: &[EDIT_LIST, IMPORT, SAMPLE], why: "" },
    Table { name: "cause_choices", reads: &[CAUSE_LIST], changes: &[EDIT_CAUSE_LIST], why: "" },
    Table { name: "assets", reads: &[ASSETS], changes: &[EDIT_ASSET, IMPORT, SAMPLE], why: "" },
    Table { name: "asset_status", reads: &[ASSETS, REPORT], changes: &[EDIT_ASSET, EDIT_REQUEST, EDIT_WORK, SAMPLE], why: "" },
    Table { name: "requests", reads: &[REQUESTS], changes: &[EDIT_REQUEST, EDIT_WORK, EDIT_READING, IMPORT, SAMPLE], why: "" },
    Table { name: "works", reads: &[WORKS, DUE_DATES], changes: &[EDIT_WORK, EDIT_REQUEST, EDIT_READING, IMPORT, SAMPLE], why: "" },
    Table { name: "work_parts", reads: &[WORKS], changes: &[EDIT_WORK, EDIT_REQUEST, SAMPLE], why: "" },
    Table { name: "work_times", reads: &[WORKS], changes: &[EDIT_WORK, SAMPLE], why: "" },
    Table { name: "work_costs", reads: &[WORKS], changes: &[EDIT_WORK, SAMPLE], why: "" },
    Table { name: "story", reads: RECORDS, changes: &[EDIT_COMMENT, SAMPLE], why: "" },
    Table { name: "causes", reads: &[WORKS, ASSETS], changes: &[EDIT_CAUSE, SAMPLE], why: "" },
    Table { name: "parts", reads: &[PARTS, FORECAST], changes: &[EDIT_PART, IMPORT, SAMPLE], why: "" },
    Table { name: "stock_log", reads: &[PARTS], changes: &[EDIT_PART, EDIT_WORK, EDIT_ORDER, IMPORT, SAMPLE], why: "" },
    Table { name: "orders", reads: &[ORDERS], changes: &[EDIT_ORDER, SAMPLE], why: "" },
    Table { name: "order_items", reads: &[ORDERS], changes: &[EDIT_ORDER, SAMPLE], why: "" },
    Table { name: "receipts", reads: &[ORDERS], changes: &[EDIT_ORDER, SAMPLE], why: "" },
    Table { name: "receipt_items", reads: &[ORDERS, MONTH_PURCHASES], changes: &[EDIT_ORDER, SAMPLE], why: "" },
    Table { name: "meters", reads: &[METERS], changes: &[EDIT_METER, SAMPLE], why: "" },
    Table { name: "readings", reads: &[READINGS, METERS], changes: &[EDIT_READING, EDIT_METER, IMPORT, SAMPLE], why: "" },
    Table { name: "rules", reads: &[METERS], changes: &[EDIT_RULE, EDIT_METER, SAMPLE], why: "" },
    Table { name: "rule_log", reads: &[METERS], changes: &[EDIT_READING, EDIT_RULE, EDIT_METER, IMPORT, SAMPLE], why: "" },
    Table { name: "alerts", reads: &[ALERTS], changes: &[REVIEW_ALERT, EDIT_READING, EDIT_METER, IMPORT, SAMPLE], why: "" },
    Table { name: "alert_finds", reads: &[ALERTS], changes: &[EDIT_READING, EDIT_METER, SAMPLE], why: "" },
    Table { name: "files", reads: RECORDS, changes: &[], why: FILES },
    Table { name: "views", reads: &[VIEWS], changes: &[EDIT_VIEW], why: "" },
    Table { name: "told", reads: &[], changes: &[], why: TOLD },
];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("file.put", "Files come from the person's own computer, chosen on the screen."),
    ("file.get", "Shows a file on the screen. equipment_maintenance_assets gives the words of the manuals of a machine."),
    ("import.read", "Reads the heads of a file for matching columns on the screen. The assistant names the columns itself."),
    ("sample.count", "The numbers are on the card of clear of equipment_maintenance_sample."),
    ("ai.request", "The assistant reads what the user says itself and calls create of equipment_maintenance_edit_request."),
    ("ai.check", "The assistant asks its own questions in the conversation."),
    ("ai.same", "The assistant compares requests itself with equipment_maintenance_requests."),
    ("ai.wrapup", "The assistant writes the report itself and calls write_report of equipment_maintenance_edit_work."),
    ("ai.brief", "The assistant reads the earlier works itself with equipment_maintenance_assets and equipment_maintenance_works."),
    ("ai.cause", "The assistant chooses the causes itself and calls save of equipment_maintenance_edit_cause."),
    ("ai.alert", "The assistant explains the readings itself and calls write of equipment_maintenance_review_alert."),
    ("ai.plate", "The assistant reads the plate itself and calls create of equipment_maintenance_edit_asset."),
    ("others.staff", "The assistant reads people with the tools of that plugin."),
    ("others.stock", "The assistant reads items with the tools of that plugin."),
    ("others.take_staff", "Takes over what the person picked from an offer on the screen. The assistant adds people with save of equipment_maintenance_edit_list."),
    ("others.take_stock", "Takes over what the person picked from an offer on the screen. The assistant adds parts with create of equipment_maintenance_edit_part."),
];
pub const ALSO_ASKS: &[&str] = &[];

fn word(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}
fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}
fn many(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "maxItems": MOST, "description": about })
}
fn one_of(of: &[&str]) -> Value {
    json!({ "type": "string", "enum": of })
}
fn fields(about: &str, props: Value) -> Value {
    json!({ "type": "object", "additionalProperties": false, "description": about, "properties": props })
}
fn rows(props: Value, need: &[&str]) -> Value {
    json!({ "type": "array", "maxItems": 5000, "items": { "type": "object", "additionalProperties": false, "required": need, "properties": props } })
}
const PRIORITY: &[&str] = &["none", "low", "medium", "high"];
const KINDS: &[&str] = &["request", "work", "asset", "part", "order", "meter", "alert"];
const TIME: &str = "Local time as YYYY-MM-DDTHH:MM, or a day as YYYY-MM-DD.";

/// The arguments of a tool that finds records of one kind, or reads one of them in full. `state` is the filter by state.
fn finds(state: &str, of: &[&str], more: Value) -> Value {
    let mut all = json!({ "id": whole("Reads this one in full. Without it, a list."), "words": word("All of them must be in the title, name, number, code or description."),
        "skip": whole("Leaves out that many of the first, for the rest of a long list.") });
    all[state] = one_of(of);
    if let (Some(all), Value::Object(more)) = (all.as_object_mut(), more) {
        all.extend(more);
    }
    all
}
fn of_asset() -> Value {
    json!({ "asset": whole("Id of a machine.") })
}
fn deleted() -> Value {
    json!({ "type": "boolean", "description": "Only deleted ones, which can be restored." })
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: OVERVIEW,
        does: "Where maintenance stands now: counts, machines that are stopped, late works, alerts to review, parts to order, the preferences, and the ids of people, locations, vendors, categories, types and reasons for the other tools. `sample` marks made-up records.",
        reads: true,
        props: || json!({}),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: REQUESTS,
        does: "Requests about breakdowns, at most 100 at a time. With `id` one in full: comments and history, its work and similar requests.",
        reads: true,
        props: || finds("status", &["pending", "approved", "done", "rejected", "cancelled"], of_asset()),
        need: &[],
        covers: &["state", "detail"],
    },
    Tool {
        name: WORKS,
        does: "Repair and maintenance works, at most 100 at a time. With `id` one in full: parts, time, costs, report, kept causes, comments and history.",
        reads: true,
        props: || finds("status", &["open", "hold", "doing", "done", "cancelled"], json!({ "asset": whole("Id of a machine."), "late": { "type": "boolean", "description": "Only late ones." }, "deleted": deleted() })),
        need: &[],
        covers: &["state", "detail"],
    },
    Tool {
        name: ASSETS,
        does: "Machines and their state, at most 100 at a time. With `id` one in full: its states, works, kept causes, meters, parts, the words of its manuals, comments and history.",
        reads: true,
        props: || finds("state", &["up", "down", "off"], json!({ "days": whole("With `id`: works of the last days, 365 without it."), "deleted": deleted() })),
        need: &[],
        covers: &["state", "detail", "history"],
    },
    Tool {
        name: PARTS,
        does: "Spare parts and their stock, at most 100 at a time. With `id` one in full: what is reserved and ordered, the stock record, comments and history.",
        reads: true,
        props: || finds("risk", &["none", "low", "medium", "high", "top"], json!({ "asset": whole("Id of a machine that uses it."), "short": { "type": "boolean", "description": "Only below their minimum." }, "deleted": deleted() })),
        need: &[],
        covers: &["state", "detail"],
    },
    Tool {
        name: ORDERS,
        does: "Purchase orders for parts, at most 100 at a time. With `id` one in full: lines with their ids, sums, receipts, comments and history.",
        reads: true,
        props: || finds("status", &["waiting", "approved", "rejected", "partial", "received", "done", "cancelled"], json!({})),
        need: &[],
        covers: &["state", "detail"],
    },
    Tool {
        name: METERS,
        does: "Meters with their last reading, at most 100 at a time. With `id` one in full: limits, rules and what they made, comments and history. equipment_maintenance_readings has the readings.",
        reads: true,
        props: || finds("state", &["caught", "calm", "empty"], of_asset()),
        need: &[],
        covers: &["state", "detail"],
    },
    Tool {
        name: READINGS,
        does: "Readings of one meter, the newest first, at most 1000 at a time. `breaks`: a rule acted on it.",
        reads: true,
        props: || json!({ "meter": whole("Id of a meter."), "days": whole("Of the last days, 30 without it, 0 for all."), "skip": whole("Leaves out that many of the newest.") }),
        need: &["meter"],
        covers: &["readings"],
    },
    Tool {
        name: ALERTS,
        does: "Alerts of unusual readings, at most 100 at a time. With `id` one in full: what was found, what is written about it, comments and history.",
        reads: true,
        props: || finds("status", &["review", "needed", "open", "watching", "checking", "solved", "dismissed"], of_asset()),
        need: &[],
        covers: &["state", "detail"],
    },
    Tool {
        name: LISTS,
        does: "The lists to pick from in full: people and teams, locations, vendors, categories of work, types of parts and machines, and reasons of a stop, with contacts and how often each is used.",
        reads: true,
        props: || json!({ "list": one_of(crate::names::LISTS) }),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: CAUSE_LIST,
        does: "The list the causes of breakdowns are picked from: categories, and under each its problems, failures, causes and remedies.",
        reads: true,
        props: || json!({}),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: VIEWS,
        does: "The saved filters of the works.",
        reads: true,
        props: || json!({}),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: FORECAST,
        does: "When a spare part runs out, falls below its minimum and must be ordered at the latest, with its risk. Without `part` it lists every part to order now, with the quantity and vendor.",
        reads: true,
        props: || json!({ "part": whole("Id of a part."), "days": { "type": "integer", "enum": [30, 60, 90, 180] } }),
        need: &[],
        covers: &["forecast", "suggest"],
    },
    Tool {
        name: REPORT,
        does: "Hours between breakdowns and hours to repair, availability, planned and unplanned stops, reasons and the machines with the most trouble, for the days from `from` to `to`.",
        reads: true,
        props: || json!({ "from": word("YYYY-MM-DD"), "to": word("YYYY-MM-DD"), "assets": many("Only these machines."), "locations": many("Only these places."), "criticality": { "type": "array", "items": one_of(&["critical", "important", "normal"]) } }),
        need: &["from", "to"],
        covers: &["report"],
    },
    Tool {
        name: DUE_DATES,
        does: "Due days of works that are still open, from the day `from` to the day `to`, both counted, at most 366 days, without the sample. The earliest first, at most 500.",
        reads: true,
        props: || json!({ "from": word("YYYY-MM-DD"), "to": word("YYYY-MM-DD") }),
        need: &["from", "to"],
        covers: &[],
    },
    Tool {
        name: MONTH_PURCHASES,
        does: "What the parts received in one month cost, without taxes, extra costs and the sample. `supply` is the sum in the smallest unit of the currency, `count` the number of receipts, `until` the last day counted.",
        reads: true,
        props: || json!({ "month": word("YYYY-MM") }),
        need: &["month"],
        covers: &[],
    },
    Tool {
        name: EXPORT,
        does: "Saves a file into the user's Downloads: `work` one work as PDF, `works` a list of works as CSV, `labels` QR labels of machines as PDF.",
        reads: false,
        props: || json!({ "what": one_of(&["work", "works", "labels"]), "ids": many("One work, works, or machines.") }),
        need: &["what", "ids"],
        covers: &["export.work", "export.works", "export.labels"],
    },
];

const ID: &str = "id";
const IDS: &str = "ids";
const FIELDS: &str = "fields";

macro_rules! act {
    ($name:literal, $does:literal, [$($need:expr),*], [$($covers:literal),+]) => {
        Act { name: $name, does: $does, needs: &[$($need),*], asks: false, covers: &[$($covers),+] }
    };
    ($name:literal, $does:literal, [$($need:expr),*], [$($covers:literal),+], asks) => {
        Act { name: $name, does: $does, needs: &[$($need),*], asks: true, covers: &[$($covers),+] }
    };
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_REQUEST,
        does: "Changes requests about breakdowns.",
        props: || {
            json!({ "id": whole("Of a request."), "ids": many("Of requests."), "keep": whole("The request to keep."), "reason": word("Shown with the request."),
                "fields": fields("Only what the user said. `stop` also records that the machine stopped.", json!({ "title": word("At most 255 letters."), "about": word(""), "priority": one_of(PRIORITY), "asset": whole(""), "location": whole(""), "person": whole("Who reports it."), "contact": word(""),
                    "stop": fields("", json!({ "planned": { "type": "boolean" }, "reason": whole("Id from `reasons`."), "since": word(TIME) })) })),
                "work": work_fields() })
        },
        acts: &[
            act!("create", "Adds a request. `fields.title` is needed.", [FIELDS], ["request.save"]),
            act!("update", "Changes a waiting request. Only the fields given.", [ID, FIELDS], ["request.save"]),
            act!("approve", "Approves a request and makes its work. Without fields in `work` those of the request are taken.", [ID, "work"], ["request.approve"]),
            act!("reject", "Turns a request down.", [ID, "reason"], ["request.decide"]),
            act!("cancel", "Withdraws a waiting request.", [ID, "reason"], ["request.decide"]),
            act!("mark_read", "Marks a request as read.", [ID], ["request.read"]),
            act!("merge", "Keeps one of several requests about the same trouble and rejects the others in `ids`.", ["keep", IDS], ["request.merge"], asks),
            act!("delete", "Deletes requests for good, and the works made from them.", [IDS], ["request.delete"], asks),
        ],
    },
    Edit {
        name: EDIT_WORK,
        does: "Changes repair and maintenance work.",
        props: || {
            json!({ "id": whole("Of a work, or of the line to remove."), "ids": many("Of works."), "reason": word(""), "work": whole("Id of a work."), "fields": work_fields(),
                "set": fields("What to set on all of them.", json!({ "status": one_of(&["open", "hold", "doing"]), "priority": one_of(PRIORITY), "assignees": many("Ids of people."), "due": word(TIME) })),
                "part": fields("`id` changes a line that is there.", json!({ "id": whole(""), "part": whole("Id of a part."), "qty": { "type": "number" }, "price": { "type": ["number", "null"], "description": "Only for this work." } })),
                "parts_to": fields("Without `lines` all parts of the work. When more would be reserved than there is, the answer has `over` and nothing changes: ask the user, then use `force` or put lines of other works back with `release`.", json!({ "state": one_of(&["assigned", "reserved", "kitted", "staged", "issued"]), "lines": many(""), "force": { "type": "boolean" }, "release": many("") })),
                "time": fields("", json!({ "id": whole(""), "kind": one_of(&["inspection", "work", "other"]), "minutes": whole(""), "rate": { "type": ["number", "null"], "description": "Cost of an hour." }, "person": whole(""), "about": word(""), "day": word("YYYY-MM-DD") })),
                "cost": fields("", json!({ "id": whole(""), "kind": one_of(&["labor", "travel", "other"]), "amount": { "type": "number" }, "person": whole(""), "about": word("") })),
                "report": fields("What is not known stays empty. `up` puts the stopped machine back to running.", json!({ "diagnosis": word(""), "repair": word(""), "trouble": word(""), "up": { "type": "boolean" } })) })
        },
        acts: &[
            act!("create", "Adds a work. `fields.title` is needed. `fields.alert` joins it to an alert.", [FIELDS], ["work.save"]),
            act!("update", "Changes a work. Only the fields given.", [ID, FIELDS], ["work.save"]),
            act!("set", "Sets status, priority, people or due time of works. Also opens finished ones again.", [IDS, "set"], ["work.set"]),
            act!("put_part", "Adds a part to a work or changes it.", ["work", "part"], ["work.part"]),
            act!("part_state", "Reserves, stages or issues the parts of a work.", ["work", "parts_to"], ["work.part_state"]),
            act!("remove_part", "Takes a part off a work. An issued one goes back into stock.", [ID], ["work.part_remove"]),
            act!("put_time", "Adds time spent, or changes it.", ["work", "time"], ["work.time"]),
            act!("remove_time", "Removes time spent.", [ID], ["work.time_remove"]),
            act!("put_cost", "Adds another cost, or changes it.", ["work", "cost"], ["work.cost"]),
            act!("remove_cost", "Removes a cost.", [ID], ["work.cost_remove"]),
            act!("write_report", "Writes diagnosis, repair and trouble without finishing.", [ID, "report"], ["work.write"]),
            act!("restore", "Brings deleted works back.", [IDS], ["work.restore"]),
            act!("complete", "Finishes a work: its parts leave the stock, its request is done.", [ID, "report"], ["work.complete"], asks),
            act!("cancel", "Cancels a work and its request. Reserved parts are free again.", [ID, "reason"], ["work.cancel"], asks),
            act!("delete", "Deletes works. They can be restored, but issued parts do not come back.", [IDS], ["work.delete"], asks),
        ],
    },
    Edit {
        name: EDIT_COMMENT,
        does: "Changes the comments on requests, works, machines, parts, orders, meters and alerts.",
        props: || {
            json!({ "id": whole("Of a comment."),
                "comment": fields("`on` is the kind of record, work without it. `id` changes a comment.", json!({ "id": whole(""), "on": one_of(KINDS), "of": whole("Id of the record."), "text": word("") })) })
        },
        acts: &[act!("save", "Writes a comment on a record, or changes one.", ["comment"], ["comment.save"]), act!("delete", "Deletes a comment for good.", [ID], ["comment.delete"], asks)],
    },
    Edit {
        name: EDIT_CAUSE,
        does: "Changes the causes of breakdowns kept with a machine and its work.",
        props: || {
            json!({ "id": whole("Of a kept cause."),
                "cause": fields("Names from equipment_maintenance_cause_list. `id` changes a kept one.", json!({ "id": whole(""), "asset": whole("Id of a machine. Without it the one of the work."), "work": whole(""), "category": word(""), "problems": names(), "failures": names(), "causes": names(), "remedies": names(), "note": word("") })) })
        },
        acts: &[act!("save", "Keeps the cause of a breakdown, or changes a kept one.", ["cause"], ["cause.save"]), act!("delete", "Deletes a kept cause for good.", [ID], ["cause.delete"], asks)],
    },
    Edit {
        name: EDIT_ASSET,
        does: "Changes machines and their state.",
        props: || {
            json!({ "id": whole("Of a machine, or of the state to remove."), "ids": many("Of machines."),
                "fields": fields("", json!({ "name": word(""), "code": word("On the QR label. Made when it is left out."), "about": word(""), "location": whole(""), "criticality": one_of(&["critical", "important", "normal"]), "serial": word(""), "year": whole(""), "maker": word(""), "model": word(""),
                    "types": many(""), "assignees": many(""), "vendor": whole(""), "parent": { "type": ["integer", "null"], "description": "The machine it belongs to." }, "parts": many("Parts it uses."), "art": art(), "simple_fixes": { "type": "boolean" } })),
                "status": fields("`off` is not tracked. A stop needs `planned`. `replace` changes the state that began at the same time.", json!({ "state": one_of(&["up", "down", "off"]), "planned": { "type": "boolean" }, "reason": whole("Id from `reasons`."), "since": word(TIME), "note": word(""), "children": { "type": "boolean" }, "replace": { "type": "boolean" } })) })
        },
        acts: &[
            act!("create", "Adds a machine. `fields.name` is needed.", [FIELDS], ["asset.save"]),
            act!("update", "Changes a machine. Only the fields given.", [ID, FIELDS], ["asset.save"]),
            act!("set_status", "Records that a machine runs, stopped or is not tracked, now or since a time.", [ID, "status"], ["asset.status"]),
            act!("restore", "Brings deleted machines back.", [IDS], ["asset.restore"]),
            act!("delete_status", "Removes one state from the record of a machine.", [ID], ["asset.status_delete"], asks),
            act!("delete", "Deletes machines. What is under them moves up.", [IDS], ["asset.delete"], asks),
        ],
    },
    Edit {
        name: EDIT_PART,
        does: "Changes spare parts and their stock.",
        props: || {
            json!({ "id": whole("Of a part."), "ids": many("Of parts."), "force_same": { "type": "boolean", "description": "Also when a part with the same name or code is there." },
                "fields": fields("When the answer has `same`, a like part is there and nothing was saved: ask the user before using force_same.", json!({ "name": word(""), "code": word(""), "about": word(""), "price": { "type": ["number", "null"] }, "types": many(""), "location": whole("Without it the first storeroom."), "bin": word(""), "stock": { "type": "number", "description": "Only for a new part." }, "low": { "type": ["number", "null"] }, "high": { "type": ["number", "null"] },
                    "assets": many("Machines that use it."), "vendor": whole(""), "vendor_code": word(""), "lead": { "type": ["integer", "null"], "description": "Days until it comes." }, "unit": word(""), "art": art() })),
                "stock": fields("`delta` above 0 restocks, with the unit price if known; below 0 takes out and needs a note.", json!({ "delta": { "type": "number" }, "price": { "type": ["number", "null"] }, "note": word("") })) })
        },
        acts: &[
            act!("create", "Adds a part. `fields.name` is needed.", [FIELDS, "force_same"], ["part.save"]),
            act!("update", "Changes a part. Only the fields given.", [ID, FIELDS, "force_same"], ["part.save"]),
            act!("change_stock", "Restocks a part or takes some out.", [ID, "stock"], ["part.stock"]),
            act!("restore", "Brings deleted parts back.", [IDS, "force_same"], ["part.restore"]),
            act!("delete", "Deletes parts. Open works show them as deleted.", [IDS], ["part.delete"], asks),
        ],
    },
    Edit {
        name: EDIT_ORDER,
        does: "Changes purchase orders for parts.",
        props: || {
            json!({ "id": whole("Of an order."), "reason": word(""),
                "fields": fields("One order for one vendor. `items` and `extras` replace all lines.", json!({ "number": word("Made when it is left out."), "vendor": whole(""), "due": word("YYYY-MM-DD"), "note": word(""),
                    "items": rows(json!({ "id": whole("Of a line that is there."), "part": { "type": ["integer", "null"] }, "name": word("For something that is not a part."), "vendor_code": word(""), "qty": { "type": "number" }, "price": { "type": "number" } }), &["qty"]),
                    "extras": rows(json!({ "name": word(""), "kind": one_of(&["amount", "percent"]), "value": { "type": "number", "description": "Below 0 for a discount." } }), &["name", "kind", "value"]) })),
                "receipt": fields("", json!({ "lines": rows(json!({ "item": whole("Id of a line of the order."), "qty": { "type": "number", "description": "What came now. Below 0 corrects." }, "price": { "type": "number" } }), &["item", "qty"]), "note": word("") })) })
        },
        acts: &[
            act!("create", "Adds an order that waits for approval.", [FIELDS], ["order.save"]),
            act!("update", "Changes an order that waits or was turned down.", [ID, FIELDS], ["order.save"]),
            act!("reject", "Turns an order down.", [ID, "reason"], ["order.reject"]),
            act!("complete", "Closes a received order.", [ID], ["order.complete"]),
            act!("reopen", "Opens a closed order again to correct what was received.", [ID], ["order.reopen"]),
            act!("approve", "Approves an order.", [ID], ["order.approve"], asks),
            act!("receive", "Puts what came into stock.", [ID, "receipt"], ["order.receive"], asks),
            act!("cancel", "Cancels an order nothing was received of.", [ID, "reason"], ["order.cancel"], asks),
        ],
    },
    Edit {
        name: EDIT_METER,
        does: "Changes meters.",
        props: || {
            json!({ "id": whole("Of a meter."),
                "fields": fields("", json!({ "name": word(""), "unit": word(""), "kind": one_of(&["gauge", "counter"]), "asset": whole(""), "location": whole(""), "every": one_of(&["none", "hour", "day", "week", "month", "year"]), "every_n": whole(""), "warn": { "type": ["number", "null"] }, "alarm": { "type": ["number", "null"] }, "side": one_of(&["high", "low"]), "watch": { "type": "boolean", "description": "Tell when readings are unusual." } })) })
        },
        acts: &[
            act!("create", "Adds a meter. Name and unit are needed.", [FIELDS], ["meter.save"]),
            act!("update", "Changes a meter. Only the fields given.", [ID, FIELDS], ["meter.save"]),
            act!("delete", "Deletes a meter with its readings, rules and alerts for good.", [ID], ["meter.delete"], asks),
        ],
    },
    Edit {
        name: EDIT_READING,
        does: "Changes the readings of a meter.",
        props: || {
            json!({ "id": whole("Of a reading."), "ids": many("Of readings."), "meter": whole("Id of a meter."),
                "readings": rows(json!({ "at": word(TIME), "value": { "type": "number" } }), &["at", "value"]),
                "reading": fields("", json!({ "at": word(TIME), "value": { "type": "number" } })) })
        },
        acts: &[
            act!("add", "Writes readings down. The answer says what rules made and whether an alert came.", ["meter", "readings"], ["reading.add"]),
            act!("update", "Corrects a reading.", [ID, "reading"], ["reading.save"]),
            act!("delete", "Deletes readings for good.", [IDS], ["reading.delete"], asks),
        ],
    },
    Edit {
        name: EDIT_RULE,
        does: "Changes the rules of a meter: what a reading does by itself.",
        props: || {
            json!({ "id": whole("Of a rule."), "meter": whole("Id of a meter."),
                "rule": fields("`every_up` and `every_down` act each time it moves by `value` from `base`.", json!({ "id": whole("Changes this rule."), "test": one_of(&["above", "below", "equal", "every_up", "every_down"]), "value": { "type": "number" }, "times": one_of(&["each", "crossing", "m_of_n", "lasting"]), "n": whole(""), "m": whole(""), "minutes": whole("For lasting."), "base": { "type": ["number", "null"] }, "act": one_of(&["request", "work"]), "priority": one_of(PRIORITY), "only_after": { "type": "boolean" }, "active": { "type": "boolean" } })) })
        },
        acts: &[act!("save", "Adds a rule to a meter or changes it.", ["meter", "rule"], ["rule.save"]), act!("delete", "Deletes a rule for good.", [ID], ["rule.delete"], asks)],
    },
    Edit {
        name: REVIEW_ALERT,
        does: "Decides about alerts of unusual readings. To make a new work for one, use create of equipment_maintenance_edit_work with `alert`.",
        props: || json!({ "id": whole("Of an alert."), "words": fields("", json!({ "observed": word(""), "todo": word("") })), "work": whole("An open work."), "reason": one_of(&["nothing", "known", "minor"]), "note": word("") }),
        acts: &[
            act!("confirm", "Says that work is needed.", [ID, "words"], ["alert.review"]),
            act!("link", "Joins the alert to an open work.", [ID, "work"], ["alert.review"]),
            act!("watch", "Keeps an eye on it without work.", [ID], ["alert.review"]),
            act!("write", "Changes what is written about it.", [ID, "words"], ["alert.write"]),
            act!("dismiss", "Closes an alert for good without work. `known` learns the new readings as usual.", [ID, "reason", "note"], ["alert.dismiss"], asks),
        ],
    },
    Edit {
        name: IMPORT,
        does: "Puts in parts, machines or readings from a table the user gave.",
        props: || {
            json!({ "kind": one_of(&["parts", "assets", "readings"]), "text": word("The table as CSV with a line of heads. Several values in one cell are divided by |."), "meter": { "type": ["integer", "null"], "description": "For readings." }, "same": one_of(&["skip", "over"]),
                "map": json!({ "type": "object", "additionalProperties": { "type": "integer" }, "description": "Column number from 0 for each field, such as name, code, stock, low, high, price, location, at or value. Without it the heads decide." }) })
        },
        acts: &[
            act!("preview", "Says what would be added, skipped and cannot be put in. Nothing is saved.", ["kind", "text", "map", "same", "meter"], ["import.plan"]),
            act!("import", "Puts the rows in.", ["kind", "text", "map", "same", "meter"], ["import.run"], asks),
        ],
    },
    Edit {
        name: EDIT_LIST,
        does: "Changes the lists to pick from: people and teams, locations, vendors, categories, types and reasons.",
        props: || {
            json!({ "id": whole("Of an entry."),
                "entry": fields("`id` changes an entry.", json!({ "id": whole(""), "list": one_of(crate::names::LISTS), "name": word(""), "team": { "type": "boolean", "description": "Of people: it is a team." }, "team_id": { "type": ["integer", "null"], "description": "Of a person." }, "contact": word("Of a person or a vendor."), "phone": word("Of a vendor."), "mail": word("Of a vendor."), "note": word("Of a vendor."), "critical": { "type": "boolean", "description": "Of a part type." } })) })
        },
        acts: &[act!("save", "Adds an entry or changes it.", ["entry"], ["name.save"]), act!("delete", "Deletes an entry and takes it out where it is used.", [ID], ["name.delete"], asks)],
    },
    Edit {
        name: EDIT_CAUSE_LIST,
        does: "Changes the list the causes of breakdowns are picked from.",
        props: || {
            json!({ "id": whole("Of an entry."),
                "entry": fields("`id` changes the name of an entry. A category has no `parent`.", json!({ "id": whole(""), "parent": { "type": ["integer", "null"], "description": "Id of the category." }, "kind": one_of(&["category", "problem", "failure", "cause", "remedy"]), "name": word("") })) })
        },
        acts: &[act!("save", "Adds an entry or renames it.", ["entry"], ["choice.save"]), act!("delete", "Deletes an entry, a category with what is under it.", [ID], ["choice.delete"], asks)],
    },
    Edit {
        name: EDIT_VIEW,
        does: "Changes the saved filters of the works.",
        props: || json!({ "id": whole("Of a saved filter."), "view": fields("`id` changes one.", json!({ "id": whole(""), "name": word(""), "filter": filter() })) }),
        acts: &[act!("save", "Adds a saved filter or changes it.", ["view"], ["view.save"]), act!("delete", "Deletes a saved filter.", [ID], ["view.delete"], asks)],
    },
    Edit {
        name: SETTINGS,
        does: "Changes the preferences. equipment_maintenance_overview has them.",
        props: || {
            json!({ "prefs": fields("", json!({ "me": { "type": ["integer", "null"], "description": "The user's id in the list of people." }, "currency": word("ISO code. Numbers stay as they are."), "rate": { "type": ["number", "null"], "description": "Usual cost of an hour of work." }, "goal_between": { "type": ["number", "null"], "description": "Hours between breakdowns." }, "goal_repair": { "type": ["number", "null"], "description": "Hours a repair may take." }, "notices": { "type": "boolean" } })) })
        },
        acts: &[act!("save", "Changes only the fields given.", ["prefs"], ["prefs.save"])],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up records to look around with.",
        props: || json!({}),
        acts: &[
            act!("load", "Adds made-up machines, works and parts to look around.", [], ["sample.load"]),
            act!("clear", "Deletes the made-up records. The user's own stay.", [], ["sample.clear"], asks),
        ],
    },
];

/// Arguments of an action that may be left out.
const MAY_MISS: &[(&str, &str, &[&str])] = &[
    (EDIT_REQUEST, "approve", &["work"]),
    (EDIT_WORK, "complete", &["report"]),
    (EDIT_WORK, "cancel", &["reason"]),
    (EDIT_PART, "create", &["force_same"]),
    (EDIT_PART, "update", &["force_same"]),
    (EDIT_PART, "restore", &["force_same"]),
    (EDIT_ORDER, "reject", &["reason"]),
    (EDIT_ORDER, "cancel", &["reason"]),
    (REVIEW_ALERT, "confirm", &["words"]),
    (REVIEW_ALERT, "dismiss", &["note"]),
    (IMPORT, "preview", &["map", "same", "meter"]),
    (IMPORT, "import", &["map", "same", "meter"]),
];

/// The arguments one action takes, and nothing beside them.
fn given(a: &Asked) -> Out<()> {
    let Some((tool, act)) = EDITS.iter().find(|e| e.name == a.tool).and_then(|e| Some((e, e.acts.iter().find(|x| x.name == a.action)?))) else { return Ok(()) };
    let all = (tool.props)();
    let mut props = json!({ "action": word("") });
    for k in act.needs {
        props[*k] = all[*k].clone();
    }
    let free = MAY_MISS.iter().find(|m| m.0 == a.tool && m.1 == a.action).map_or(&[][..], |m| m.2);
    let need: Vec<&str> = act.needs.iter().filter(|k| !free.contains(k)).copied().collect();
    args::check(&format!("`{}` of {}", a.action, a.tool), a.args, &props, &need)
}

fn art() -> Value {
    json!({ "type": "string", "enum": crate::assets::ARTS, "description": "The drawing shown without a photo. Without it, it follows from the name." })
}

fn filter() -> Value {
    let chosen = |about: &str| json!({ "type": "array", "items": { "type": ["integer", "string"] }, "description": about });
    let about = |key: &str| match key {
        "assignee" => "Ids of people, 0 for nobody.",
        "due" => "due_late, due_today, due_week or due_none.",
        "ready" => "ready_all, ready_some or ready_no.",
        "asset" | "location" | "category" => "Ids.",
        "priority" => "none, low, medium or high.",
        "kind" => "reactive, preventive or other.",
        _ => "open, hold, doing, done or cancelled.",
    };
    let props: Map<String, Value> = crate::names::FILTER.iter().map(|k| (k.to_string(), chosen(about(k)))).collect();
    fields("A work must fit one of the entries of every field.", Value::Object(props))
}

fn names() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "maxItems": 10 })
}

fn work_fields() -> Value {
    fields("", json!({ "title": word("At most 255 letters."), "about": word(""), "priority": one_of(PRIORITY), "kind": one_of(&["reactive", "preventive", "other"]), "asset": { "type": ["integer", "null"] }, "location": { "type": ["integer", "null"] }, "assignees": many("Ids of people."), "estimate": { "type": ["integer", "null"], "description": "Minutes." },
        "start": word(TIME), "due": word(TIME), "categories": many(""), "vendor": { "type": ["integer", "null"] }, "alert": whole("Only for a new work."), "parts": rows(json!({ "part": whole(""), "qty": { "type": "number" }, "price": { "type": ["number", "null"] } }), &["part", "qty"]) }))
}

// ---------- times as text ----------
const TIMES: &[&str] = &["due", "start", "since", "until", "at", "created", "updated", "started", "done", "approved", "closed", "deleted", "issued", "edited", "from", "to", "now"];

/// Milliseconds as local text, and without what only the screen draws.
fn readable(v: Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.into_iter()
                .filter(|(k, _)| !matches!(k.as_str(), "thumb" | "qr" | "art" | "spark" | "version" | "depth"))
                .map(|(k, v)| match v.as_i64() {
                    Some(ms) if TIMES.contains(&k.as_str()) && ms > 100_000_000_000 => (k, json!(local(ms).format("%Y-%m-%dT%H:%M").to_string())),
                    _ => (k, readable(v)),
                })
                .collect(),
        ),
        Value::Array(a) => a.into_iter().map(readable).collect(),
        other => other,
    }
}

fn time_in(text: &str, key: &str) -> Out<i64> {
    let t = text.trim().replace(' ', "T");
    if let Some(d) = day(&json!(t)) {
        // A day alone: work begins at its start, everything else counts from noon.
        return Ok(if key == "start" { start_of(d) } else { moment(d.and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default())) });
    }
    ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"].iter().find_map(|f| NaiveDateTime::parse_from_str(&t, f).ok()).map(moment).ok_or_else(|| tell(format!("`{key}` must be YYYY-MM-DDTHH:MM or YYYY-MM-DD in local time. Nothing was changed.")))
}

/// Times in the arguments as milliseconds. `due` of an order is a day and stays one.
fn times_in(v: &Value, order: bool) -> Out<Value> {
    Ok(match v {
        Value::Object(o) => {
            let mut out = Map::new();
            for (k, v) in o {
                match v.as_str() {
                    Some(t) if matches!(k.as_str(), "due" | "start" | "since" | "at") && !(order && k == "due") => {
                        if k == "due" {
                            out.insert("due_time".into(), json!(t.trim().len() > 10));
                        }
                        out.insert(k.clone(), json!(time_in(t, k)?));
                    }
                    _ => {
                        out.insert(k.clone(), times_in(v, order)?);
                    }
                }
            }
            Value::Object(out)
        }
        Value::Array(a) => a.iter().map(|v| times_in(v, order)).collect::<Out<Value>>()?,
        other => other.clone(),
    })
}

/// The server's errors are keys for the screen. The assistant gets the English words.
fn plain(app: &App, e: Fault) -> Fault {
    if e.0 == USER_ERROR && (e.1.starts_with("bad.") || e.1.starts_with("error.")) { tell(format!("{} ({}) Nothing was changed.", app.env().texts.t("en", &e.1, &[]), e.1)) } else { e }
}

// ---------- tools that run at once ----------
pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    if let Some(t) = TOOLS.iter().find(|t| t.name == name) {
        self::args::check(name, args, &(t.props)(), t.need)?;
    }
    app::ready(app)?;
    let env = app.env();
    let c = app.db()?;
    let x = Cx { c: &c, env: &env, now: now_ms() };
    let read = |method: &str, args: Value| app::read(&x, method, &args).map_err(|e| plain(app, e));
    match name {
        OVERVIEW => {
            let state = read("state", json!({}))?;
            let list = |key: &str, keep: &dyn Fn(&Value) -> bool| state[key].as_array().into_iter().flatten().filter(|r| keep(r)).take(50).map(|r| slim(&state, key, r)).collect::<Vec<_>>();
            let report = read("report", json!({ "from": x.today().to_string(), "to": x.today().to_string() }))?;
            let names: Map<String, Value> = state["names"].as_object().into_iter().flatten().map(|(k, l)| (k.clone(), l.as_array().into_iter().flatten().map(|n| json!({ "id": n["id"], "name": n["name"], "team": n["team"] })).map(|mut n| { if n["team"] != true { n.as_object_mut().map(|o| o.remove("team")); } n }).collect())).collect();
            let out = json!({ "now": x.now, "counts": state["counts"], "tiles": report["tiles"], "stopped": list("assets", &|a| a["state"] == "down"), "late": list("works", &|w| w["late"] == true), "alerts": list("alerts", &|a| a["status"] == "review"),
                "to_order": read("suggest", json!({}))?["rows"], "names": names, "prefs": state["prefs"], "sample": state["sample"] });
            done("Where maintenance stands now.", readable(out))
        }
        REQUESTS => records(&x, "request", "status", args, &read),
        WORKS => records(&x, "work", "status", args, &read),
        ASSETS => records(&x, "asset", "state", args, &read),
        PARTS => records(&x, "part", "risk", args, &read),
        ORDERS => records(&x, "order", "status", args, &read),
        METERS => records(&x, "meter", "state", args, &read),
        ALERTS => records(&x, "alert", "status", args, &read),
        READINGS => {
            let all = read("readings", json!({ "meter": args["meter"], "days": args["days"].as_i64().unwrap_or(30) }))?;
            let all = all["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
            let rows: Vec<&Value> = all.iter().rev().skip(skipped(args)?).take(MOST_READINGS).collect();
            done(format!("{} readings.", all.len()), readable(json!({ "readings": rows, "count": all.len() })))
        }
        LISTS => {
            let mut all = read("state", json!({}))?["names"].take();
            if let Some(list) = args["list"].as_str() {
                all = json!({ list: all[list] });
            }
            done("The lists.", all)
        }
        CAUSE_LIST => done("The list of causes.", json!({ "categories": read("state", json!({}))?["causes"] })),
        VIEWS => done("The saved filters.", json!({ "views": read("state", json!({}))?["views"] })),
        DUE_DATES => done("Due days of open works.", crate::others::due_dates(&x, args)?),
        MONTH_PURCHASES => done("What the parts received in the month cost.", crate::others::month_purchases(&x, args)?),
        FORECAST => match args["part"].as_i64() {
            Some(part) => done("What comes in and goes out, day by day.", readable(read("forecast", json!({ "id": part, "days": args["days"].as_i64().unwrap_or(90) }))?)),
            None => {
                let mut out = read("suggest", json!({}))?;
                let parts = db::all(&c, "SELECT p.id, p.name, n.name FROM parts p LEFT JOIN names n ON n.id = p.vendor_id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
                for r in out["rows"].as_array_mut().into_iter().flatten() {
                    if let Some(p) = parts.iter().find(|p| r["part"] == p.0) {
                        r["name"] = json!(p.1);
                        r["vendor_name"] = json!(p.2);
                    }
                }
                done("Parts to order now.", out)
            }
        },
        REPORT => done("The report.", read("report", json!({ "from": args["from"], "to": args["to"], "asset": ids(&args["assets"]), "location": ids(&args["locations"]), "criticality": args["criticality"] }))?),
        EXPORT => {
            let all = ids(&args["ids"]);
            let first = *all.first().ok_or_else(|| tell("`ids` must hold at least one id."))?;
            let made = match args["what"].as_str() {
                Some("work") => read("export.work", json!({ "id": first }))?,
                Some("works") => read("export.works", json!({ "ids": all }))?,
                Some("labels") => read("export.labels", json!({ "ids": all }))?,
                _ => return Err(tell("`what` must be work, works or labels.")),
            };
            Ok(json!({ "summary": "Saved in Downloads.", "files": made["files"], "result": { "names": made["names"] } }))
        }
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn skipped(args: &Value) -> Out<usize> {
    usize::try_from(args["skip"].as_i64().unwrap_or(0)).map_err(|_| tell("`skip` must be 0 or more."))
}

/// The records of one kind that fit, or one of them in full. `state` is the field its filter by state looks at.
fn records(x: &Cx, kind: &str, state: &str, args: &Value, read: &dyn Fn(&str, Value) -> Rpc) -> Rpc {
    if !args["id"].is_null() {
        if let Some(k) = args.as_object().into_iter().flatten().find(|(k, v)| !v.is_null() && !["id", "days"].contains(&k.as_str())) {
            return Err(tell(format!("`{}` is for a list. Give `id` without it.", k.0)));
        }
        return one_record(x, kind, args, read);
    }
    if !args["days"].is_null() {
        return Err(tell("`days` needs `id`."));
    }
    let all = read("state", json!({}))?;
    let key = format!("{kind}s");
    let from = if args["deleted"] == true { &all["trash"][&key] } else { &all[&key] };
    if args["deleted"] == true && let Some(k) = [state, "asset", "late", "short"].iter().find(|k| !args[**k].is_null()) {
        return Err(tell(format!("Deleted ones are found by `words` only, not by `{k}`.")));
    }
    let words: Vec<String> = s(args, "words").to_lowercase().split_whitespace().map(|w| w.trim_start_matches('#').to_string()).filter(|w| !w.is_empty()).collect();
    let fits = |r: &Value| {
        let row = slim(&all, &key, r);
        let text = ["number", "title", "name", "code", "about", "asset_name", "location_name", "vendor_name", "vendor_code", "person_name", "reason", "unit"].iter().filter_map(|k| match &row[*k] { Value::String(t) => Some(t.clone()), Value::Number(n) => Some(n.to_string()), _ => None }).collect::<Vec<_>>().join("\n").to_lowercase();
        let asset = args["asset"].as_i64().is_none_or(|a| r["asset"] == a || ids(&r["assets"]).contains(&a));
        let flag = |k: &str| args[k].as_bool().is_none_or(|on| !on || r[k] == true);
        (asset && flag("late") && flag("short") && (args[state].is_null() || r[state] == args[state]) && words.iter().all(|w| text.contains(w))).then_some(row)
    };
    let found: Vec<Value> = from.as_array().into_iter().flatten().filter_map(fits).collect();
    let count = found.len();
    let page: Vec<Value> = found.into_iter().skip(skipped(args)?).take(MOST).collect();
    done(format!("{count} found."), readable(json!({ key: page, "count": count })))
}

fn one_record(x: &Cx, kind: &str, args: &Value, read: &dyn Fn(&str, Value) -> Rpc) -> Rpc {
    let of = id(args, "id")?;
    let mut d = read("detail", json!({ "kind": kind, "id": of }))?;
    if kind == "asset" {
        let works = ids(&read("history", json!({ "asset": of, "days": args["days"].as_i64().filter(|d| *d > 0).unwrap_or(365) }))?["works"]);
        let state = read("state", json!({}))?;
        d["work_history"] = state["works"].as_array().into_iter().flatten().filter(|w| w["id"].as_i64().is_some_and(|i| works.contains(&i))).take(MOST).map(|w| slim(&state, "works", w)).collect();
        let mut room = 20_000;
        d["manual"] = crate::files::manual_pages(x, of)?.into_iter().take_while(|p| { room -= p.3.len() as i64; room > 0 }).map(|(_, name, page, words)| json!({ "file": name, "page": page, "words": words })).collect();
    }
    done("Read.", readable(d))
}

/// A line of a list with the names behind its ids.
fn slim(state: &Value, key: &str, r: &Value) -> Value {
    let mut out = r.clone();
    let name = |list: &Value, id: &Value| list.as_array().into_iter().flatten().find(|n| n["id"] == *id).map(|n| n["name"].clone());
    let named = |list: &str, id: &Value| name(&state["names"][list], id);
    if let Some(o) = out.as_object_mut() {
        for (field, list) in [("location", "locations"), ("vendor", "vendors"), ("person", "people")] {
            if let Some(n) = r[field].as_i64().and_then(|_| named(list, &r[field])) {
                o.insert(format!("{field}_name"), n);
            }
        }
        if let Some(n) = r["asset"].as_i64().and_then(|_| name(&state["assets"], &r["asset"])) {
            o.insert("asset_name".into(), n);
        }
        if let Some(n) = r["meter"].as_i64().and_then(|_| name(&state["meters"], &r["meter"])) {
            o.insert("name".into(), n);
        }
        if key == "works" {
            o.insert("assignee_names".into(), r["assignees"].as_array().into_iter().flatten().filter_map(|i| named("people", i)).collect());
        }
    }
    out
}

// ---------- tools that change things ----------
struct Job {
    method: &'static str,
    args: Value,
    said: &'static str,
}

fn with(id: &Value, fields: &Value) -> Value {
    let mut o = fields.as_object().cloned().unwrap_or_default();
    if !id.is_null() {
        o.insert("id".into(), id.clone());
        o.insert("force".into(), json!(true));
    }
    Value::Object(o)
}

fn beside(mut a: Value, key: &str, v: &Value) -> Value {
    a[key] = v.clone();
    a
}

fn some_ids(a: &Value) -> Out<Vec<i64>> {
    let all = ids(&a["ids"]);
    if all.is_empty() || all.len() > MOST { Err(tell(format!("`ids` must hold 1 to {MOST} ids. Nothing was changed."))) } else { Ok(all) }
}

fn job(tool: &str, action: &str, a: &Value) -> Out<Job> {
    let a = &times_in(a, tool.ends_with("_order"))?;
    let j = |method, args, said| Ok(Job { method, args, said });
    let own = json!({ "id": a["id"] });
    let same = |fields: Value| if a["force_same"].is_boolean() { beside(fields, "force_same", &a["force_same"]) } else { fields };
    match (tool.trim_start_matches("equipment_maintenance_"), action) {
        ("edit_request", "create") => j("request.save", with(&Value::Null, &a["fields"]), "Request added."),
        ("edit_request", "update") => j("request.save", with(&a["id"], &a["fields"]), "Request changed."),
        ("edit_request", "approve") => j("request.approve", json!({ "id": a["id"], "again": true, "work": a["work"] }), "Approved. The work is there."),
        ("edit_request", "reject" | "cancel") => j("request.decide", json!({ "id": a["id"], "act": action, "reason": a["reason"] }), "Done."),
        ("edit_request", "mark_read") => j("request.read", json!({ "id": a["id"], "read": true }), "Marked as read."),
        ("edit_request", "merge") => j("request.merge", json!({ "keep": a["keep"], "reject": some_ids(a)? }), "One request kept, the others rejected."),
        ("edit_request", "delete") => j("request.delete", json!({ "ids": some_ids(a)? }), "Deleted."),
        ("edit_work", "create") => j("work.save", with(&Value::Null, &a["fields"]), "Work added."),
        ("edit_work", "update") => j("work.save", with(&a["id"], &a["fields"]), "Work changed."),
        ("edit_work", "set") => j("work.set", beside(with(&Value::Null, &a["set"]), "ids", &json!(some_ids(a)?)), "Set."),
        ("edit_work", "put_part") => j("work.part", beside(with(&Value::Null, &a["part"]), "work", &a["work"]), "Part kept on the work."),
        ("edit_work", "part_state") => j("work.part_state", json!({ "work": a["work"], "ids": a["parts_to"]["lines"], "state": a["parts_to"]["state"], "force": a["parts_to"]["force"], "release": a["parts_to"]["release"] }), "The parts have the new state."),
        ("edit_work", "remove_part") => j("work.part_remove", own, "Part removed."),
        ("edit_work", "put_time") => j("work.time", beside(with(&Value::Null, &a["time"]), "work", &a["work"]), "Time kept."),
        ("edit_work", "remove_time") => j("work.time_remove", own, "Time removed."),
        ("edit_work", "put_cost") => j("work.cost", beside(with(&Value::Null, &a["cost"]), "work", &a["work"]), "Cost kept."),
        ("edit_work", "remove_cost") => j("work.cost_remove", own, "Cost removed."),
        ("edit_work", "write_report") => j("work.write", with(&a["id"], &a["report"]), "Report written."),
        ("edit_comment", "save") => j("comment.save", json!({ "id": a["comment"]["id"], "kind": a["comment"]["on"].as_str().unwrap_or("work"), "of": a["comment"]["of"], "text": a["comment"]["text"] }), "Comment written."),
        ("edit_cause", "save") => j("cause.save", with(&Value::Null, &a["cause"]), "Cause kept."),
        ("edit_work", "restore") => j("work.restore", json!({ "ids": some_ids(a)? }), "Restored."),
        ("edit_work", "complete") => j("work.complete", with(&a["id"], &a["report"]), "Finished."),
        ("edit_work", "cancel") => j("work.cancel", json!({ "id": a["id"], "reason": a["reason"] }), "Canceled."),
        ("edit_work", "delete") => j("work.delete", json!({ "ids": some_ids(a)? }), "Deleted. They can be restored."),
        ("edit_comment", "delete") => j("comment.delete", own, "Comment deleted."),
        ("edit_cause", "delete") => j("cause.delete", own, "Cause deleted."),
        ("edit_asset", "create") => j("asset.save", with(&Value::Null, &a["fields"]), "Machine added."),
        ("edit_asset", "update") => j("asset.save", with(&a["id"], &a["fields"]), "Machine changed."),
        ("edit_asset", "set_status") => j("asset.status", with(&a["id"], &a["status"]), "State recorded."),
        ("edit_asset", "restore") => j("asset.restore", json!({ "ids": some_ids(a)? }), "Restored."),
        ("edit_asset", "delete_status") => j("asset.status_delete", own, "State removed."),
        ("edit_asset", "delete") => j("asset.delete", json!({ "ids": some_ids(a)? }), "Deleted. They can be restored."),
        ("edit_part", "create") => j("part.save", same(with(&Value::Null, &a["fields"])), "Part added."),
        ("edit_part", "update") => j("part.save", same(with(&a["id"], &a["fields"])), "Part changed."),
        ("edit_part", "change_stock") => j("part.stock", with(&a["id"], &a["stock"]), "Stock changed."),
        ("edit_part", "restore") => j("part.restore", json!({ "ids": some_ids(a)?, "force_same": a["force_same"] }), "Restored."),
        ("edit_part", "delete") => j("part.delete", json!({ "ids": some_ids(a)? }), "Deleted. They can be restored."),
        ("edit_order", "create") => j("order.save", with(&Value::Null, &a["fields"]), "Order added. It waits for approval."),
        ("edit_order", "update") => j("order.save", with(&a["id"], &a["fields"]), "Order changed."),
        ("edit_order", "receive") => j("order.receive", with(&a["id"], &a["receipt"]), "Received into stock."),
        ("edit_order", "approve") => j("order.approve", own, "Approved."),
        ("edit_order", "complete") => j("order.complete", own, "Closed."),
        ("edit_order", "reopen") => j("order.reopen", own, "Open again."),
        ("edit_order", "reject") => j("order.reject", json!({ "id": a["id"], "reason": a["reason"] }), "Turned down."),
        ("edit_order", "cancel") => j("order.cancel", json!({ "id": a["id"], "reason": a["reason"] }), "Canceled."),
        ("edit_meter", "create") => j("meter.save", with(&Value::Null, &a["fields"]), "Meter added."),
        ("edit_meter", "update") => j("meter.save", with(&a["id"], &a["fields"]), "Meter changed."),
        ("edit_reading", "add") => j("reading.add", json!({ "meter": a["meter"], "rows": a["readings"] }), "Readings written down."),
        ("edit_reading", "update") => j("reading.save", with(&a["id"], &a["reading"]), "Reading corrected."),
        ("edit_rule", "save") => j("rule.save", beside(with(&Value::Null, &a["rule"]), "meter", &a["meter"]), "Rule kept."),
        ("edit_meter", "delete") => j("meter.delete", own, "Meter deleted."),
        ("edit_reading", "delete") => j("reading.delete", json!({ "ids": some_ids(a)? }), "Readings deleted."),
        ("edit_rule", "delete") => j("rule.delete", own, "Rule deleted."),
        ("review_alert", "confirm") => j("alert.review", beside(with(&a["id"], &a["words"]), "act", &json!("need")), "Work is needed. Now add it with `alert`."),
        ("review_alert", "link") => j("alert.review", json!({ "id": a["id"], "act": "link", "work": a["work"] }), "Joined to the work."),
        ("review_alert", "watch") => j("alert.review", json!({ "id": a["id"], "act": "watch" }), "Watching it."),
        ("review_alert", "write") => j("alert.write", with(&a["id"], &a["words"]), "Written."),
        ("review_alert", "dismiss") => j("alert.dismiss", json!({ "id": a["id"], "reason": a["reason"], "note": a["note"] }), "Dismissed."),
        ("import_rows", "preview") => j("import.plan", a.clone(), "This is what would happen. Nothing is saved."),
        ("import_rows", "import") => j("import.run", a.clone(), "Put in."),
        ("edit_list", "save") => j("name.save", with(&Value::Null, &a["entry"]), "Kept."),
        ("edit_cause_list", "save") => j("choice.save", with(&Value::Null, &a["entry"]), "Kept."),
        ("edit_view", "save") => j("view.save", with(&Value::Null, &a["view"]), "Kept."),
        ("settings", "save") => j("prefs.save", with(&Value::Null, &a["prefs"]), "Kept."),
        ("sample", "load") => j("sample.load", json!({}), "Made-up records are there."),
        ("edit_list", "delete") => j("name.delete", own, "Deleted."),
        ("edit_cause_list", "delete") => j("choice.delete", own, "Deleted."),
        ("edit_view", "delete") => j("view.delete", own, "Deleted."),
        ("sample", "clear") => j("sample.clear", json!({}), "The made-up records are gone."),
        _ => Err(tell(format!("unknown action: {action}"))),
    }
}

/// The columns of an import by its heads, when the assistant named none.
fn mapped(x: &Cx, mut args: Value) -> Out<Value> {
    if args["map"].as_object().is_none_or(Map::is_empty) {
        args["map"] = app::read(x, "import.read", &args)?["map"].clone();
    }
    Ok(args)
}

/// What an action would do now.
pub fn plan(a: &Asked) -> Out<Plan> {
    given(a)?;
    let env = a.app.env();
    let x = Cx { c: a.db, env: &env, now: now_ms() };
    if db::setting(x.c, "first")?.is_null() {
        crate::names::first(&x)?;
    }
    let mut job = job(a.tool, a.action, a.args)?;
    if job.method == "part.save" && job.args["id"].is_null() && job.args["location"].is_null() {
        job.args["location"] = json!(crate::import::storeroom(&x)?);
    }
    if job.method.starts_with("import.") {
        job.args = mapped(&x, job.args).map_err(|e| plain(a.app, e))?;
    }
    let card = card(a, &x, &job).map_err(|e| plain(a.app, e))?;
    let texts = env.texts.clone();
    let work = move |c: &plugin_kit::rusqlite::Connection| {
        let x = Cx { c, env: &env, now: now_ms() };
        let run = if job.method == "import.plan" { app::read } else { app::write };
        let out = run(&x, job.method, &job.args).map_err(|e| if e.1.starts_with("bad.") || e.1.starts_with("error.") { tell(format!("{} ({}) Nothing was changed.", texts.t("en", &e.1, &[]), e.1)) } else { e })?;
        for (key, said) in [("over", "Nothing was changed: more would be reserved than there is. `over` says how much and who else holds it."), ("same", "Nothing was changed: there is a like one already."), ("gone", "It was deleted. Nothing was changed.")] {
            if out[key].is_array() || out[key] == true {
                return done(said, readable(out));
            }
        }
        db::bump(c)?;
        done(job.said, readable(out))
    };
    Ok(match card {
        Some((title, rows, touches)) => Plan::card(title, rows, &touches, work),
        None => Plan::quiet(work),
    })
}

type Card = (String, Vec<(String, String)>, String);

/// The card of an action that asks: what it is about, and everything it touches as one text.
fn card(a: &Asked, x: &Cx, job: &Job) -> Out<Option<Card>> {
    let c = a.db;
    let label = |key: &str| a.t(&format!("card.{key}"), &[]);
    let all = ids(&job.args["ids"]);
    let list = |names: Vec<String>| {
        let more = names.len().saturating_sub(NAMED);
        let mut lines: Vec<String> = names.into_iter().take(NAMED).collect();
        if more > 0 {
            lines.push(a.t("card.more", &[("n", more.to_string())]));
        }
        lines.join("\n")
    };
    // Rows of a table as (what the person knows it by, what changes with every change of it).
    let known = |sql: &str, of: &[i64]| -> Out<Vec<(String, String)>> {
        of.iter().map(|i| db::one(c, sql, [i], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.ok_or_else(|| tell(format!("There is no record {i}. Nothing was changed.")))).collect()
    };
    const REQUEST: &str = "SELECT '#' || number || ' ' || title, version || status FROM requests WHERE id = ?1";
    const WORK: &str = "SELECT '#' || number || ' ' || title, version || status FROM works WHERE id = ?1 AND deleted IS NULL";
    let named = |title: &str, rows: Vec<(String, String)>| {
        let touched = rows.iter().map(|r| format!("{}/{}", r.0, r.1)).collect::<Vec<_>>().join("|");
        let mut lines = vec![];
        if rows.len() > 1 {
            lines.push((label("count"), rows.len().to_string()));
        }
        lines.push((label("which"), list(rows.into_iter().map(|r| r.0).collect())));
        (label(title), lines, touched)
    };
    let one = [job.args["id"].as_i64().unwrap_or(0)];
    let text = |key: &str| s(&job.args, key);
    Ok(Some(match job.method {
        "request.merge" => {
            let keep = known(REQUEST, &[id(&job.args, "keep")?])?;
            let others = known(REQUEST, &ids(&job.args["reject"]))?;
            let touched = format!("{keep:?}{others:?}");
            (label("merge"), vec![(label("keep"), keep[0].0.clone()), (label("reject"), list(others.into_iter().map(|r| r.0).collect()))], touched)
        }
        "request.delete" => {
            let mut card = named("delete_request", known(REQUEST, &all)?);
            let works = db::all(c, "SELECT '#' || w.number || ' ' || w.title FROM works w JOIN requests r ON r.work_id = w.id WHERE w.deleted IS NULL AND r.id IN (SELECT value FROM json_each(?1))", [json!(all).to_string()], |r| r.get::<_, String>(0))?;
            if !works.is_empty() {
                card.2 += &works.join("|");
                card.1.push((label("with_works"), list(works)));
            }
            card
        }
        "work.complete" => {
            let mut card = named("complete", known(WORK, &one)?);
            let parts = db::all(c, "SELECT p.name, w.qty, p.stock, p.unit FROM work_parts w JOIN parts p ON p.id = w.part_id WHERE w.work_id = ?1 AND w.state <> 'issued' ORDER BY w.id", one, |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))?;
            if !parts.is_empty() {
                card.2 += &format!("{parts:?}");
                card.1.push((label("stock"), list(parts.into_iter().map(|(name, qty, stock, unit)| format!("{name}: {} → {} {unit}", number(stock, QTY), number(stock - qty, QTY))).collect())));
            }
            for key in ["diagnosis", "repair", "trouble"].into_iter().filter(|k| !text(k).is_empty()) {
                card.1.push((a.t(&format!("pdf.{key}"), &[]), text(key)));
            }
            if job.args["up"] == true {
                card.1.push((label("machine"), a.t("state.up", &[])));
            }
            card
        }
        "work.cancel" => {
            let mut card = named("cancel_work", known(WORK, &one)?);
            if !text("reason").is_empty() {
                card.1.push((label("reason"), text("reason")));
            }
            card
        }
        "work.delete" => named("delete_work", known(WORK, &all)?),
        "comment.delete" => named("delete_comment", known("SELECT body, coalesce(edited, at) || '' FROM story WHERE id = ?1 AND what = 'comment'", &one)?),
        "cause.delete" => named("delete_cause", known("SELECT a.name || ': ' || c.category || ' ' || c.note, c.at || c.problems || c.causes FROM causes c JOIN assets a ON a.id = c.asset_id WHERE c.id = ?1", &one)?),
        "asset.status_delete" => {
            let found = db::one(c, "SELECT a.name, s.state, s.planned, s.reason, s.since FROM asset_status s JOIN assets a ON a.id = s.asset_id WHERE s.id = ?1", one, |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<bool>>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)))?;
            let (name, state, planned, reason, since) = found.ok_or_else(|| tell("There is no such state. Nothing was changed."))?;
            let state = if state == "down" { if planned == Some(true) { "planned" } else { "unplanned" } } else { state.as_str() };
            let line = format!("{} {} {reason}", local(since).format("%Y-%m-%d %H:%M"), a.t(&format!("state.{state}"), &[]));
            (label("delete_status"), vec![(label("which"), name.clone()), (label("state"), line.trim().to_string())], format!("{name}{line}"))
        }
        "asset.delete" => {
            let mut card = named("delete_asset", known("SELECT name || ' (' || code || ')', version || '' FROM assets WHERE id = ?1 AND deleted IS NULL", &all)?);
            let under = db::count(c, "SELECT count(*) FROM assets WHERE deleted IS NULL AND parent_id IN (SELECT value FROM json_each(?1))", [json!(all).to_string()])?;
            if under > 0 {
                card.2 += &under.to_string();
                card.1.push((label("under"), under.to_string()));
            }
            card
        }
        "part.delete" => named("delete_part", known("SELECT name, version || '/' || stock FROM parts WHERE id = ?1 AND deleted IS NULL", &all)?),
        "order.approve" | "order.cancel" | "order.receive" => {
            let d = app::read(x, "detail", &json!({ "kind": "order", "id": one[0] }))?;
            let vendor = db::one(c, "SELECT name FROM names WHERE id = ?1", [d["vendor"].as_i64().unwrap_or(0)], |r| r.get::<_, String>(0))?.unwrap_or_default();
            let mut lines = vec![(label("which"), format!("{} {vendor}", d["number"].as_str().unwrap_or_default()).trim().to_string())];
            let items = d["items"].as_array().cloned().unwrap_or_default();
            if job.method == "order.receive" {
                let came = job.args["lines"].as_array().into_iter().flatten().filter_map(|l| Some(format!("{}: {}", items.iter().find(|i| i["id"] == l["item"])?["name"].as_str()?, number(units(&l["qty"], QTY)?, QTY)))).collect::<Vec<_>>();
                if came.is_empty() {
                    return Err(tell("`receipt.lines` must name lines of this order. equipment_maintenance_orders gives their ids. Nothing was changed."));
                }
                lines.push((label("received"), list(came)));
            } else {
                lines.push((label("items"), list(items.iter().map(|i| format!("{} × {}", i["name"].as_str().unwrap_or_default(), i["qty"])).collect())));
                lines.push((label("total"), format!("{} {}", d["sums"]["total"], crate::common::prefs(x)?.currency)));
            }
            let title = match job.method { "order.approve" => "approve_order", "order.cancel" => "cancel_order", _ => "receive_order" };
            (label(title), lines, format!("{}{}{}{}", d["version"], d["status"], d["items"], d["receipts"]))
        }
        "meter.delete" => {
            let mut card = named("delete_meter", known("SELECT name, version || '' FROM meters WHERE id = ?1", &one)?);
            let n = db::count(c, "SELECT count(*) FROM readings WHERE meter_id = ?1", one)?;
            card.1.push((label("readings"), n.to_string()));
            card.2 += &n.to_string();
            card
        }
        "reading.delete" => {
            let rows = all.iter().map(|i| db::one(c, "SELECT m.name, m.unit, r.value, r.at FROM readings r JOIN meters m ON m.id = r.meter_id WHERE r.id = ?1", [i], |r| Ok((format!("{} {} {}, {}", r.get::<_, String>(0)?, number(r.get(2)?, crate::common::READING), r.get::<_, String>(1)?, local(r.get(3)?).format("%Y-%m-%d %H:%M")), String::new())))?.ok_or_else(|| tell(format!("There is no reading {i}. Nothing was changed.")))).collect::<Out<Vec<_>>>()?;
            named("delete_reading", rows)
        }
        "rule.delete" => {
            let (name, test, value) = db::one(c, "SELECT m.name, r.test, r.value FROM rules r JOIN meters m ON m.id = r.meter_id WHERE r.id = ?1", one, |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?.ok_or_else(|| tell("There is no such rule. Nothing was changed."))?;
            let line = a.t(&format!("meters.test_{test}"), &[("value", number(value, crate::common::READING).to_string())]);
            named("delete_rule", vec![(format!("{name}: {line}"), String::new())])
        }
        "alert.dismiss" => {
            let reason = text("reason");
            if !["nothing", "known", "minor"].contains(&reason.as_str()) {
                return Err(tell("`reason` must be nothing, known or minor. Nothing was changed."));
            }
            let mut card = named("dismiss", known("SELECT m.name, a.version || a.status FROM alerts a JOIN meters m ON m.id = a.meter_id WHERE a.id = ?1", &one)?);
            card.1.push((label("reason"), a.t(&format!("dismiss.{reason}"), &[])));
            card
        }
        "import.run" => {
            let p = app::read(x, "import.plan", &job.args)?;
            let over = job.args["same"] == "over";
            let mut lines = vec![(label("new"), p["new"].to_string()), (label(if over { "over" } else { "skip" }), p["same"].to_string())];
            if p["bad"].as_array().is_some_and(|b| !b.is_empty()) {
                lines.push((label("bad"), p["bad"].as_array().map_or(0, Vec::len).to_string()));
            }
            lines.push((label("which"), list(p["rows"].as_array().into_iter().flatten().filter_map(|r| r["name"].as_str().map(String::from)).collect())));
            (label("import"), lines, p.to_string())
        }
        "name.delete" => {
            let mut card = named("delete_entry", known("SELECT name, list FROM names WHERE id = ?1", &one)?);
            let state = app::read(x, "state", &json!({}))?;
            let uses = state["names"].as_object().into_iter().flatten().flat_map(|(_, l)| l.as_array().into_iter().flatten()).find(|n| n["id"] == one[0]).and_then(|n| n["uses"].as_i64()).unwrap_or(0);
            card.1.push((label("uses"), uses.to_string()));
            card.2 += &uses.to_string();
            card
        }
        "choice.delete" => named("delete_entry", known("SELECT name, kind FROM cause_choices WHERE id = ?1", &one)?),
        "view.delete" => named("delete_entry", known("SELECT name, filter FROM views WHERE id = ?1", &one)?),
        "sample.clear" => {
            let n = app::read(x, "sample.count", &json!({}))?;
            if n["delete"] == 0 && n["keep"] == 0 {
                return Err(tell("There are no made-up records."));
            }
            (label("clear_sample"), vec![(label("count"), n["delete"].to_string()), (label("kept"), n["keep"].to_string())], n.to_string())
        }
        _ => return Ok(None),
    }))
}
