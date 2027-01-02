//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first.
use crate::app::{self, meant};
use crate::edit::Ed;
use crate::sheet::{self, commas, label};
use crate::store::{self, Filing};
use crate::view::{self, View};
use crate::{business, dates, others, sample};
use plugin_kit::rpc::{Fault, Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env, Table};

pub const DATES: &str = "coop_disclosure_dates";
const OVERVIEW: &str = "coop_disclosure_overview";
const RULE: &str = "coop_disclosure_check_rule";
const FILINGS: &str = "coop_disclosure_filings";
const COMPARE: &str = "coop_disclosure_compare";
const TEXTS: &str = "coop_disclosure_texts";
const OFFICERS: &str = "coop_disclosure_officers";
const RECORDS: &str = "coop_disclosure_records";
const MEETINGS: &str = "coop_disclosure_meetings";
const BUSINESSES: &str = "coop_disclosure_businesses";
const ATTACHMENTS: &str = "coop_disclosure_attachments";
const CHECKLIST: &str = "coop_disclosure_checklist";
const READ: &str = "coop_disclosure_read_document";
const DRAFT: &str = "coop_disclosure_draft";
const SHEET: &str = "coop_disclosure_fill_sheet";
const OFFERS: &str = "coop_disclosure_suggestions";
const E_FILING: &str = "coop_disclosure_edit_filing";
const E_VALUE: &str = "coop_disclosure_edit_value";
const E_TEXT: &str = "coop_disclosure_edit_text";
const E_OFFICER: &str = "coop_disclosure_edit_officer";
const E_RECORD: &str = "coop_disclosure_edit_record";
const E_MEETING: &str = "coop_disclosure_edit_meeting";
const E_BUSINESS: &str = "coop_disclosure_edit_business";
const E_ATTACHMENT: &str = "coop_disclosure_edit_attachment";
const E_CHECK: &str = "coop_disclosure_edit_check";
const E_SAMPLE: &str = "coop_disclosure_sample";

pub const DATA: &[Table] = &[
    Table { name: "filings", reads: &[FILINGS, OVERVIEW, DATES], changes: &[E_FILING, E_SAMPLE], why: "" },
    Table { name: "cells", reads: &[COMPARE, SHEET], changes: &[E_VALUE], why: "" },
    Table { name: "decisions", reads: &[COMPARE], changes: &[E_VALUE], why: "" },
    Table { name: "texts", reads: &[TEXTS, SHEET], changes: &[E_TEXT], why: "" },
    Table { name: "officers", reads: &[OFFICERS], changes: &[E_OFFICER], why: "" },
    Table { name: "records", reads: &[RECORDS], changes: &[E_RECORD], why: "" },
    Table { name: "meetings", reads: &[MEETINGS], changes: &[E_MEETING], why: "" },
    Table { name: "tables", reads: &[BUSINESSES], changes: &[E_BUSINESS], why: "" },
    Table { name: "businesses", reads: &[BUSINESSES], changes: &[E_BUSINESS], why: "" },
    Table { name: "attachments", reads: &[ATTACHMENTS], changes: &[E_ATTACHMENT], why: "" },
    Table { name: "checks", reads: &[CHECKLIST], changes: &[E_CHECK], why: "" },
    Table { name: "revisions", reads: &[FILINGS], changes: &[E_FILING], why: "" },
    Table { name: "offers", reads: &[OFFERS], changes: &[], why: "The last answers of other plugins. coop_disclosure_suggestions asks them again." },
];

const KINDS: [&str; 5] = crate::items::KINDS;

fn filing() -> Value {
    json!({ "type": "integer", "description": "Id of a filing, from coop_disclosure_filings. Without it, the person's own unsubmitted filing with the nearest deadline. The answer names the one that was used." })
}
fn day(what: &str) -> Value {
    json!({ "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": format!("{what}, YYYY-MM-DD.") })
}
fn ver() -> Value {
    json!({ "type": "integer", "description": "The `ver` you read. When something else changed it since, nothing is changed and you get what is there now. Leave out for something new." })
}
fn row_id(from: &str) -> Value {
    json!({ "type": "integer", "description": format!("Its id, from {from}. Leave out to add a new one.") })
}
fn just_filing() -> Value {
    json!({ "filing": filing() })
}

const fn reading(name: &'static str, does: &'static str, covers: &'static [&'static str]) -> Tool {
    Tool { name, does, reads: true, props: just_filing, need: &[], covers }
}

pub const TOOLS: &[Tool] = &[
    reading(OVERVIEW, "Whether a cooperative has to file its yearly management disclosure, why, until when, and what is still to do: `counts` (decide: sources differ, write: empty, check, files, checks), `todo` the most important first, the least legal reserve and the 40 % share of the main business. `none`: nothing was started.", &["state", "widget"]),
    Tool {
        name: RULE,
        does: "Tells from the kind and size of a cooperative alone whether it has to disclose, and the deadline. Keeps nothing.",
        reads: true,
        props: || json!({
            "kind": { "type": "string", "enum": KINDS, "description": "general: general cooperative; social: social cooperative; _union: a federation; mixed_union: of different kinds." },
            "members": { "type": "integer", "minimum": 0, "description": "Members at the end of the year. For general_union, of all member cooperatives." },
            "capital": { "type": "integer", "minimum": 0, "description": "Paid-in capital in won, as the general assembly approved it." },
            "end": day("Last day of the fiscal year"),
        }),
        need: &["kind", "end"],
        covers: &["judge"],
    },
    Tool { name: FILINGS, does: "Every filing, the newest first: kind, fiscal year, status (draft, submitted, revising, revised), deadline, days left, and the revisions with their reasons. `sample` marks the made-up one.", reads: true, props: || json!({}), need: &[], covers: &[] },
    Tool {
        name: COMPARE,
        does: "Every item with its value in each source (approved: closing report the assembly approved, book: accounting, roster: list of members, result: business results, only: not compared), where it stands in the paper, its status and `use`, the value to disclose. diff and stale have to be decided with coop_disclosure_edit_value, derived follows from `waits`. Also the sums that are wrong inside one source.",
        reads: true,
        props: || json!({ "filing": filing(), "only": { "type": "string", "enum": ["open", "all"], "description": "open: only what differs or has to be looked at. Default all." } }),
        need: &[],
        covers: &[],
    },
    reading(TEXTS, "The written fields of a filing: name, founding day, trade, numbers, address, purpose, summaries of plan and results and the reason for a share under 40 %.", &[]),
    reading(OFFICERS, "The officers of a filing: post, name, career, and whether they are an employee.", &[]),
    reading(RECORDS, "Lines with a day: history of the cooperative, contributions to the community, inspections and what was done.", &[]),
    reading(MEETINGS, "Meetings from the minutes and from the list of activities, how they pair up (`pairs`), and which assembly approved the plan and the closing.", &[]),
    reading(BUSINESSES, "The tables of the main business: type, basis, rows with plan and results, and the share of the main business, which has to reach 40 %.", &[]),
    reading(ATTACHMENTS, "The attachments the disclosure needs, which are ready, and which are made public and must be free of personal data.", &[]),
    reading(CHECKLIST, "The checklist. `auto` ones follow from the data, the others are ticked by the person.", &[]),
    Tool {
        name: READ,
        does: "Finds amounts, numbers of people, meetings, businesses and fields in the text of a document. Keeps nothing: put in what is right with the edit tools. Of a roster it only counts the members on the last day of the year.",
        reads: true,
        props: || json!({
            "filing": filing(),
            "source": { "type": "string", "enum": ["approved", "book", "result", "roster", "minutes", "papers"], "description": "approved: closing report; book: financial statements; result: business results; papers: bylaws, registration and permits." },
            "text": { "type": "string", "maxLength": 200_000, "description": "The text of the document." },
            "ai": { "type": "boolean", "description": "Also let the app's model read it. Default false: by rules only." },
        }),
        need: &["source", "text"],
        covers: &["read", "roster"],
    },
    Tool {
        name: DRAFT,
        does: "Drafts a summary of the plan or the results from what the person has, lines on the community, or a reason for an item whose sources differ. `odd` are sentences with a number the source does not have: they must be put right first. Keeps nothing.",
        reads: true,
        props: || json!({
            "filing": filing(),
            "what": { "type": "string", "enum": ["plan", "result", "community", "reason"] },
            "text": { "type": "string", "maxLength": 200_000, "description": "For plan, result and community: what to write it from." },
            "item": { "type": "string", "description": "For reason: the item, from coop_disclosure_compare." },
        }),
        need: &["what"],
        covers: &["draft", "reason"],
    },
    Tool {
        name: SHEET,
        does: "One step of the disclosure in the order of the site: label, value to copy, where it comes from. `state` decide: the sources differ and it has no value yet.",
        reads: true,
        props: || json!({ "filing": filing(), "step": { "type": "integer", "minimum": 1, "maximum": 4, "description": "1: the cooperative, 2: closing, 3: meetings, 4: business." } }),
        need: &["step"],
        covers: &["sheet"],
    },
    reading(OFFERS, "What other plugins know about the year: people employed on its last day and the sales. Only for reference; coop_disclosure_edit_value puts one in.", &["offers"]),
    Tool { name: DATES, does: "Deadlines from `from` to `to`, both counted, without the sample and what was submitted.", reads: true, props: || json!({ "from": day("First day"), "to": day("Last day") }), need: &["from", "to"], covers: &[] },
];

const VALUE_ROW: &str = "Item keys and sources are those of coop_disclosure_compare; numbers of a business are biz.<id>.plan and biz.<id>.done.";

pub const EDITS: &[Edit] = &[
    Edit {
        name: E_FILING,
        does: "Starts and changes filings. A submitted one is locked until `revise`.",
        props: || json!({
            "filing": filing(), "ver": ver(),
            "kind": { "type": "string", "enum": KINDS },
            "nonprofit": { "type": "boolean", "description": "Optional, for mixed_union. Default true." },
            "start": day("Optional. First day of the fiscal year"), "end": day("Last day of the fiscal year"),
            "no_board": { "type": "boolean", "description": "Optional. True when the assembly decided to have no board, only below 10 members." },
            "day": day("The day it was submitted on the site"),
            "reason": { "type": "string", "maxLength": 1000, "description": "Why it is revised." },
        }),
        acts: &[
            Act { name: "add", does: "Starts a filing for a fiscal year. What stays the same is taken over from the last one. `start` is optional.", needs: &["kind", "end", "start", "nonprofit"], asks: false, covers: &["filing.add"] },
            Act { name: "change", does: "Changes kind, fiscal year or board. Send only what changes, with `ver`.", needs: &["filing", "ver", "kind", "start", "end", "nonprofit", "no_board"], asks: false, covers: &["filing.edit"] },
            Act { name: "submit", does: "Marks it as submitted, after the person did that on the site. Locks it.", needs: &["filing", "day"], asks: false, covers: &["filing.submit"] },
            Act { name: "unsubmit", does: "Takes the mark back.", needs: &["filing"], asks: false, covers: &["filing.unsubmit"] },
            Act { name: "revise", does: "Unlocks a submitted filing to correct it. What changes from then on is marked.", needs: &["filing", "reason"], asks: false, covers: &["filing.revise"] },
            Act { name: "delete", does: "Removes a filing with everything in it.", needs: &["filing"], asks: true, covers: &["filing.delete"] },
        ],
    },
    Edit {
        name: E_VALUE,
        does: "Changes values of the sources and decides which one is used.",
        props: || json!({
            "filing": filing(), "ver": ver(),
            "rows": { "type": "array", "minItems": 1, "maxItems": 100, "description": VALUE_ROW, "items": { "type": "object", "additionalProperties": false, "required": ["item", "side", "value"], "properties": {
                "item": { "type": "string" }, "side": { "type": "string", "enum": ["approved", "book", "roster", "result", "only"] }, "value": { "type": "integer", "description": "In won, or a count. A loss is negative." },
                "unit": { "type": "integer", "description": "The unit it was written in, in won: 1000 for thousands. Default 1." },
                "doc": { "type": "string", "maxLength": 80, "description": "Name of the paper." }, "spot": { "type": "string", "maxLength": 80, "description": "Page or line." }, "around": { "type": "string", "maxLength": 120, "description": "The line it stands in." }, "ver": ver(),
            } } },
            "item": { "type": "string", "description": VALUE_ROW },
            "side": { "type": "string", "enum": ["approved", "book", "roster", "result", "only", "other"], "description": "The source. For decide also other, with `value`." },
            "value": { "type": "integer", "description": "Only for decide with side other." },
            "reason": { "type": "string", "maxLength": 500, "description": "Why this value is the right one. The person's reason, not a guess." },
            "stamp": { "type": "string", "description": "The `stamp` of the item you read." },
        }),
        acts: &[
            Act { name: "set", does: "Puts in up to 100 values, all or none.", needs: &["filing", "rows"], asks: false, covers: &["value.put"] },
            Act { name: "clear", does: "Empties one value of one source.", needs: &["filing", "item", "side", "ver"], asks: true, covers: &["value.clear"] },
            Act { name: "decide", does: "Decides the value of an item of status diff or stale. One with `waits` follows from those items: decide them. `value` only with side other.", needs: &["filing", "item", "side", "value", "reason", "stamp"], asks: false, covers: &["value.decide"] },
            Act { name: "undecide", does: "Takes a decision back.", needs: &["filing", "item"], asks: false, covers: &["value.undecide"] },
            Act { name: "ack", does: "Marks a difference of status check as looked at.", needs: &["filing", "item", "stamp"], asks: false, covers: &["value.ack"] },
        ],
    },
    Edit {
        name: E_TEXT,
        does: "Changes a written field.",
        props: || json!({
            "filing": filing(), "ver": ver(),
            "key": { "type": "string", "enum": ["name", "founded", "trade_kind", "trade_type", "bizno", "permit", "targets", "targets_other", "address", "branch1", "branch2", "phone", "web", "purpose", "organs", "plan", "result", "unmet", "microloan"] },
            "value": { "type": "string", "maxLength": 5000, "description": "founded: YYYY-MM-DD. bizno: 10 digits, or none. microloan: yes or no. organs: general, delegates, board with commas. targets: the codes of coop_disclosure_texts with commas." },
            "doc": { "type": "string", "maxLength": 80, "description": "Optional. Name of the paper." }, "spot": { "type": "string", "maxLength": 80, "description": "Optional. Page or line." },
        }),
        acts: &[
            Act { name: "set", does: "Writes one field.", needs: &["filing", "key", "value", "doc", "spot", "ver"], asks: false, covers: &["text.put"] },
            Act { name: "clear", does: "Empties one field.", needs: &["filing", "key", "ver"], asks: true, covers: &["text.put"] },
        ],
    },
    Edit {
        name: E_OFFICER,
        does: "Changes the officers.",
        props: || json!({
            "filing": filing(), "ver": ver(), "row": row_id(OFFICERS),
            "post": { "type": "string", "enum": ["chair", "director", "auditor"] }, "name": { "type": "string", "maxLength": 60 }, "career": { "type": "string", "maxLength": 500 }, "employee": { "type": "boolean" },
        }),
        acts: &[
            Act { name: "save", does: "Adds an officer, or changes the one of `row`. Send only what changes.", needs: &["filing", "row", "post", "name", "career", "employee", "ver"], asks: false, covers: &["officer.put"] },
            Act { name: "delete", does: "Removes one.", needs: &["filing", "row"], asks: true, covers: &["officer.delete"] },
        ],
    },
    Edit {
        name: E_RECORD,
        does: "Changes the lines with a day.",
        props: || json!({
            "filing": filing(), "ver": ver(), "row": row_id(RECORDS),
            "kind": { "type": "string", "enum": ["history", "community", "oversight"], "description": "history: at most 5 lines." }, "day": day("The day"), "body": { "type": "string", "maxLength": 1000 },
        }),
        acts: &[
            Act { name: "save", does: "Adds a line, or changes the one of `row`. Send only what changes.", needs: &["filing", "row", "kind", "day", "body", "ver"], asks: false, covers: &["record.put"] },
            Act { name: "delete", does: "Removes one.", needs: &["filing", "row"], asks: true, covers: &["record.delete"] },
        ],
    },
    Edit {
        name: E_MEETING,
        does: "Changes the meetings.",
        props: || json!({
            "filing": filing(), "ver": ver(), "row": row_id(MEETINGS),
            "side": { "type": "string", "enum": ["minutes", "activity"], "description": "minutes: there are minutes of it. activity: it is on the list to disclose." },
            "kind": { "type": "string", "enum": ["general", "delegates", "board", "other"] }, "day": day("The day"), "time": { "type": "string", "description": "HH:MM." }, "place": { "type": "string", "maxLength": 200 },
            "total": { "type": "integer", "minimum": 0, "description": "All who may come." }, "present": { "type": "integer", "minimum": 0 }, "decided": { "type": "string", "maxLength": 1000 },
            "note": { "type": "string", "maxLength": 200, "description": "For assemblies regular or special, else free." },
            "plan_ok": { "type": "boolean", "description": "This assembly approved the plan of the year." }, "closing_ok": { "type": "boolean", "description": "This assembly approved the closing of the year." },
            "reason": { "type": "string", "maxLength": 500, "description": "Why there are no minutes. Empty takes it back." },
        }),
        acts: &[
            Act { name: "save", does: "Adds a meeting, or changes the one of `row`. Send only what changes.", needs: &["filing", "row", "side", "kind", "day", "time", "place", "total", "present", "decided", "note", "plan_ok", "closing_ok", "ver"], asks: false, covers: &["meeting.put"] },
            Act { name: "waive", does: "Lets a meeting of the list stand without minutes.", needs: &["filing", "row", "reason"], asks: false, covers: &["meeting.waive"] },
            Act { name: "delete", does: "Removes one.", needs: &["filing", "row"], asks: true, covers: &["meeting.delete"] },
        ],
    },
    Edit {
        name: E_BUSINESS,
        does: "Changes the tables of the main business. Their numbers are set with coop_disclosure_edit_value.",
        props: || json!({
            "filing": filing(), "ver": ver(), "row": row_id(BUSINESSES),
            "type": { "type": "string", "enum": business::TYPES, "description": "local: for the region; service: social services for the vulnerable; jobs: jobs for the vulnerable; entrusted: by the state; benefit: other public benefit." },
            "on": { "type": "boolean", "description": "Whether the cooperative does this type. Default true." },
            "basis": { "type": "string", "enum": ["cost", "people", "hours", "times", "wages", "heads"], "description": "What is counted. local and benefit: cost, people, hours, times; service: people, hours, times; jobs: wages, heads; entrusted: cost." },
            "main": { "type": "boolean", "description": "Part of the main business." }, "name": { "type": "string", "maxLength": 100 },
        }),
        acts: &[
            Act { name: "table", does: "Turns a type on or off, and sets its basis while it has no numbers.", needs: &["filing", "type", "on", "basis", "ver"], asks: false, covers: &["table.set"] },
            Act { name: "change_basis", does: "Changes the basis of a type and empties its numbers.", needs: &["filing", "type", "basis"], asks: true, covers: &["table.set"] },
            Act { name: "save", does: "Adds a business to a type, or changes the one of `row`. Send only what changes.", needs: &["filing", "row", "type", "main", "name", "ver"], asks: false, covers: &["business.put"] },
            Act { name: "delete", does: "Removes a business with its numbers.", needs: &["filing", "row"], asks: true, covers: &["business.delete"] },
        ],
    },
    Edit {
        name: E_ATTACHMENT,
        does: "Changes what is noted about an attachment. The file itself is not kept.",
        props: || json!({
            "filing": filing(), "ver": ver(), "key": { "type": "string", "description": "From coop_disclosure_attachments." }, "ready": { "type": "boolean" }, "file": { "type": "string", "maxLength": 120, "description": "Name of the file." },
            "cleaned": { "type": "boolean", "description": "The person took out resident numbers, private contacts and addresses." }, "note": { "type": "string", "maxLength": 200 },
        }),
        acts: &[Act { name: "set", does: "Send only what changes.", needs: &["filing", "key", "ready", "file", "cleaned", "note", "ver"], asks: false, covers: &["attachment.put"] }],
    },
    Edit {
        name: E_CHECK,
        does: "Ticks the checklist.",
        props: || json!({ "filing": filing(), "key": { "type": "string", "description": "From coop_disclosure_checklist, one that is not `auto`." }, "on": { "type": "boolean" } }),
        acts: &[Act { name: "set", does: "Ticks or unticks one, after the person looked at it.", needs: &["filing", "key", "on"], asks: false, covers: &["check.put"] }],
    },
    Edit {
        name: E_SAMPLE,
        does: "The made-up cooperative to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Adds it.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "clear", does: "Removes it. The person's own filings stay.", needs: &[], asks: true, covers: &["sample.clear"] },
        ],
    },
];

/// An error of the screen, as an instruction for the assistant.
fn explain(e: Fault) -> Fault {
    let Some(key) = e.1.strip_prefix("error.") else { return e };
    let text = match key {
        "gone" => "There is no such filing. coop_disclosure_filings gives the ids there are.",
        "locked" => "This filing was submitted and is locked. First call coop_disclosure_edit_filing with action revise and a reason.",
        "kind" => "`kind` must be general, general_union, social, social_union or mixed_union.",
        "period" => "The fiscal year must end after it starts and last at most a year.",
        "overlap" => "Another filing covers a part of this fiscal year. Change that one, or send another period.",
        "number" => "A whole number is needed, within what the field takes.",
        "negative" => "This item cannot be negative.",
        "too_big" => "The number is too large for this item.",
        "date" => "A day must exist and be YYYY-MM-DD, a time HH:MM.",
        "submit_day" => "`day` must be after the end of the fiscal year and not after today.",
        "reason" => "`reason` is needed. Ask the person for it.",
        "text_long" => "A text is longer than the field takes. Shorten it.",
        "bizno" => "`bizno` must be 10 digits, or none.",
        "present" => "`present` cannot be more than `total`.",
        "history_full" => "The history takes 5 lines. Change or remove one first.",
        "name" => "`name` is needed.",
        "body" => "`body` is needed.",
        "undecided" => "`main` is needed: part of the main business or not.",
        "no_board" => "Only a cooperative with fewer than 10 members can go without a board.",
        "status" => "That is not possible in the state this is in now.",
        "side" => "There is no such item, source or key here. Read the filing again for the ones there are.",
        "nothing" => "There is nothing to work on: the text or `rows` is empty, or has more than 100 rows.",
        "too_long" => "The text is longer than 200,000 characters. Send it in parts.",
        _ => return e,
    };
    tell(format!("{text} Nothing was changed."))
}

fn named(f: &Filing) -> Value {
    json!({ "id": f.id, "year": f.year(), "kind": f.kind, "start": f.start, "end": f.end, "status": f.status, "sample": f.sample, "ver": f.ver })
}
fn say(f: &Filing) -> String {
    format!("Filing {} of fiscal year {}{}", f.id, f.year(), if f.sample { ", the made-up sample" } else { "" })
}

pub fn run(app: &App, name: &str, a: &Value) -> Rpc {
    answer(app, name, a).map_err(explain)
}

fn answer(app: &App, name: &str, a: &Value) -> Rpc {
    match name {
        RULE => {
            let out = app::judge(app, a)?;
            let said = match out["judge"]["verdict"].as_str() {
                Some("yes") => "It has to disclose",
                Some("no") => "It does not have to disclose",
                _ => "It cannot be told yet: see `missing`",
            };
            return done(format!("{said}. Deadline {}.", s(&out["due"], "date")), out);
        }
        FILINGS => return filings(app),
        DATES => {
            let (from, to) = (s(a, "from"), s(a, "to"));
            if dates::parse(&from).is_none() || dates::parse(&to).is_none() || from > to {
                return Err(tell("`from` and `to` must be days as YYYY-MM-DD, `from` not after `to`."));
            }
            let out = others::dates(app, &from, &to)?;
            return done(format!("{} deadlines.", out["dates"].as_array().map_or(0, Vec::len)), out);
        }
        _ => {}
    }
    let Some(id) = meant(&app.db()?, a)? else {
        if name == OVERVIEW {
            return done("Nothing was started yet. coop_disclosure_edit_filing with action add starts a filing.", json!({ "none": true }));
        }
        return Err(tell("There is no filing yet. Start one with coop_disclosure_edit_filing, action add."));
    };
    let v = app::load(app, id)?;
    let f = v.kept.filing.clone();
    let env = app.env();
    let whole = v.json(&env, view::tell_office(&app.db()?, &v)?);
    let (said, mut out) = match name {
        OVERVIEW => (
            format!("{} days to the deadline {}. {} to decide, {} to write.", v.left(), v.due(), v.counts.decide, v.counts.write),
            pick(&whole, &["judge", "due", "closing_first", "submitted_on", "late", "counts", "todo", "reserve", "ratio", "unmet_needed", "warn", "steps", "done"]),
        ),
        COMPARE => compare(&env, &v, &whole, s(a, "only") == "open"),
        TEXTS => ("Its written fields.".into(), pick(&whole, &["texts"])),
        OFFICERS => (format!("{} officers.", v.kept.officers.len()), pick(&whole, &["officers"])),
        RECORDS => (format!("{} lines.", v.kept.records.len()), pick(&whole, &["records"])),
        MEETINGS => (format!("{} pairs are open.", v.pairs.iter().filter(|p| p.open()).count()), pick(&whole, &["meetings", "pairs", "approvals", "no_board"])),
        BUSINESSES => {
            let mut out = pick(&whole, &["tables", "ratio", "unmet_needed"]);
            for r in out["tables"].as_array_mut().into_iter().flatten().filter_map(|t| t["rows"].as_array_mut()).flatten() {
                for part in ["plan", "done"] {
                    r[part] = json!(v.used(&format!("biz.{}.{part}", r["id"])));
                }
            }
            (format!("{} types.", v.tables.iter().filter(|t| t.live).count()), out)
        }
        ATTACHMENTS => (format!("{} needed attachments are not ready.", v.counts.files), with_names(&env, pick(&whole, &["attachments"]), "attachments", "attach")),
        CHECKLIST => (format!("{} not done.", v.checks.iter().filter(|c| !c.ok).count()), with_names(&env, pick(&whole, &["checks"]), "checks", "check")),
        READ => {
            let text = a["text"].as_str().unwrap_or_default();
            let source = s(a, "source");
            let out = if source == "roster" { app.call("roster", &json!({ "id": id, "text": text }))? } else { app::read(app, &json!({ "id": id, "side": source, "text": text, "ai": a["ai"] }))? };
            ("Nothing was kept. Check it with the person and put in what is right.".into(), out)
        }
        DRAFT => {
            let what = s(a, "what");
            let out = if what == "reason" { app::reason(app, id, &s(a, "item"))? } else { app::write_draft(app, id, &what, a["text"].as_str().unwrap_or_default())? };
            (if out["by"] == "none" { "No model answered. Write it yourself from what the person gave you.".into() } else { "A draft. Nothing was kept.".to_string() }, out)
        }
        SHEET => (format!("Step {}.", a["step"]), sheet::sheet(&env, &v, a["step"].as_i64().unwrap_or(1))),
        OFFERS => {
            let out = others::offers(app, id)?;
            (format!("{} suggestions.", out["offers"].as_array().map_or(0, Vec::len)), out)
        }
        _ => return Err(tell(format!("unknown tool: {name}"))),
    };
    out["filing"] = named(&f);
    done(format!("{}. {said}", say(&f)), out)
}

fn pick(whole: &Value, keys: &[&str]) -> Value {
    json!(keys.iter().map(|k| (k.to_string(), whole[*k].clone())).collect::<plugin_kit::serde_json::Map<_, _>>())
}

fn with_names(env: &Env, mut out: Value, list: &str, texts: &str) -> Value {
    for r in out[list].as_array_mut().into_iter().flatten() {
        r["name"] = json!(env.texts.t(&env.lang, &format!("{texts}.{}", s(r, "key")), &[]));
    }
    out
}

fn compare(env: &Env, v: &View, whole: &Value, open: bool) -> (String, Value) {
    let rows: Vec<Value> = v
        .order
        .iter()
        .flat_map(|(_, keys)| keys)
        .filter(|k| !open || matches!(v.items[*k].status, "diff" | "stale" | "derived" | "check"))
        .map(|k| {
            let mut e = whole["items"][k].clone();
            e["item"] = json!(k);
            e["label"] = json!(label(env, v, k));
            if let Some(o) = e.as_object_mut() {
                o.retain(|k, x| !(x.is_null() || matches!(k.as_str(), "use_unit" | "group" | "past" | "check" | "money")));
            }
            e
        })
        .collect();
    let undecided = v.items.values().filter(|e| e.undecided()).count();
    let mut out = pick(whole, &["inner", "reserve"]);
    out["items"] = json!(rows);
    (format!("{undecided} items to decide."), out)
}

fn filings(app: &App) -> Rpc {
    let c = app.db()?;
    let today = dates::now(&c)?.0;
    let mut out = vec![];
    for f in store::filings(&c)? {
        let v = View::load(&c, f.id, &today)?;
        let mut row = named(&f);
        row["name"] = json!(v.text("name"));
        row["due"] = json!(v.due());
        row["left"] = json!(v.left());
        row["verdict"] = json!(v.judge.verdict);
        row["submitted_on"] = json!(f.submitted_on);
        row["no_board"] = json!(f.no_board);
        row["revisions"] = json!(v.kept.revisions.iter().map(|(day, reason, changed)| json!({ "day": day, "reason": reason, "changed": changed })).collect::<Vec<_>>());
        out.push(row);
    }
    done(format!("{} filings.", out.len()), json!({ "filings": out }))
}

// ---------- changes ----------
/// The method of the screen that does the work of an action that does not ask.
fn method(tool: &str, action: &str) -> &'static str {
    match (tool, action) {
        (E_FILING, "add") => "filing.add",
        (E_FILING, "change") => "filing.edit",
        (E_FILING, "submit") => "filing.submit",
        (E_FILING, "unsubmit") => "filing.unsubmit",
        (E_FILING, _) => "filing.revise",
        (E_VALUE, "set") => "value.put",
        (E_VALUE, "decide") => "value.decide",
        (E_VALUE, "undecide") => "value.undecide",
        (E_VALUE, _) => "value.ack",
        (E_TEXT, _) => "text.put",
        (E_OFFICER, _) => "officer.put",
        (E_RECORD, _) => "record.put",
        (E_MEETING, "waive") => "meeting.waive",
        (E_MEETING, _) => "meeting.put",
        (E_BUSINESS, "table") => "table.set",
        (E_BUSINESS, _) => "business.put",
        (E_ATTACHMENT, _) => "attachment.put",
        _ => "check.put",
    }
}

/// Without the number it was read with, only an empty place is written to.
fn guard(v: &mut Value) {
    if v["ver"].is_null() {
        v["ver"] = json!(0);
    }
}

/// One row: what is there now, with what was sent over it.
fn row_of(c: &Connection, id: i64, tool: &str, a: &Value) -> Out<Value> {
    let mut row = json!({});
    if let Some(n) = a["row"].as_i64() {
        let now = match tool {
            E_OFFICER => store::officers(c, id)?.into_iter().find(|x| x["id"] == n),
            E_RECORD => store::records(c, id)?.into_iter().find(|x| x["id"] == n),
            E_MEETING => store::meeting(c, id, n)?.map(|m| m.json()),
            _ => store::businesses(c, id)?.into_iter().find(|b| b.id == n).map(|b| json!({ "id": b.id, "type": b.kind, "main": b.main, "name": b.name })),
        };
        row = now.ok_or_else(|| tell(format!("There is no row {n} in filing {id}. Nothing was changed. Read the rows again.")))?;
        row["ver"] = json!(0);
    }
    for (k, v) in a.as_object().into_iter().flatten().filter(|(k, v)| !v.is_null() && !matches!(k.as_str(), "action" | "filing" | "row")) {
        row[k] = v.clone();
    }
    Ok(row)
}

/// The arguments of the method, from those of the tool.
fn args_of(c: &Connection, id: i64, tool: &str, action: &str, a: &Value) -> Out<Value> {
    let mut m = a.clone();
    m["id"] = json!(id);
    match (tool, action) {
        (E_OFFICER | E_RECORD | E_MEETING | E_BUSINESS, "save") => m = json!({ "id": id, "row": row_of(c, id, tool, a)? }),
        (E_VALUE, "set") => {
            for r in m["rows"].as_array_mut().into_iter().flatten() {
                guard(r);
                r["by"] = json!("ai");
            }
        }
        (E_TEXT, _) => {
            let (key, value) = (s(a, "key"), s(a, "value"));
            if value.is_empty() || (matches!(key.as_str(), "targets" | "organs") && crate::edit::words(&key, &value).is_empty()) {
                return Err(tell("Nothing would be left in this field. Use action clear to empty it. Nothing was changed."));
            }
            guard(&mut m);
        }
        (E_FILING, "change") | (E_ATTACHMENT, _) => guard(&mut m),
        (E_BUSINESS, "table") => {
            let now = store::table(c, id, &s(a, "type"))?;
            if m["on"].is_null() {
                m["on"] = json!(true);
            }
            if let Some(t) = &now && !a["basis"].is_null() && a["basis"] != t.basis && numbers(c, id, &t.kind)? > 0 {
                return Err(tell("This type has numbers, and another basis empties them. Use action change_basis. Nothing was changed."));
            }
            guard(&mut m);
        }
        _ => {}
    }
    Ok(m)
}

fn numbers(c: &Connection, id: i64, kind: &str) -> Out<usize> {
    let rows: Vec<String> = store::businesses(c, id)?.iter().filter(|b| b.kind == kind).map(|b| format!("biz.{}.", b.id)).collect();
    Ok(store::kept(c, id)?.cells.iter().filter(|(k, _)| rows.iter().any(|r| k.starts_with(r))).map(|(_, sides)| sides.len()).sum())
}

pub fn plan(a: &Asked) -> Out<Plan> {
    make(a).map_err(explain)
}

fn make(a: &Asked) -> Out<Plan> {
    let c = a.db;
    let env = a.app.env();
    let today = dates::now(c)?.0;
    if a.tool == E_SAMPLE {
        if a.action == "load" {
            return Ok(Plan::quiet(move |c| {
                let out = sample::load(&Ed { c, env: &env, today: &today })?;
                done(if out["added"] == true { "The made-up cooperative was added." } else { "It is there already." }, out)
            }));
        }
        let f = sample::find(c)?.ok_or_else(|| tell("There is no sample to remove."))?;
        let rows = filing_rows(a, c, &f)?;
        return Ok(Plan::card(a.t("card.clear_sample", &[]), rows, &touched(c, f.id)?, |c| done("The sample was removed.", sample::clear(c)?)));
    }
    if (a.tool, a.action) == (E_FILING, "add") {
        let args = a.args.clone();
        return Ok(Plan::quiet(move |c| {
            let out = Ed { c, env: &env, today: &today }.change("filing.add", &args).map_err(explain)?;
            done(format!("Filing {} was started.", out["id"]), out)
        }));
    }
    let id = meant(c, a.args)?.ok_or_else(|| tell("There is no filing yet. Start one with coop_disclosure_edit_filing, action add. Nothing was changed."))?;
    if matches!(a.action, "delete" | "clear" | "change_basis") {
        return card(a, id, env, today);
    }
    let (method, args) = (method(a.tool, a.action), args_of(c, id, a.tool, a.action, a.args)?);
    let f = store::filing(c, id)?;
    if (a.tool, a.action) == (E_VALUE, "decide") && !f.locked() {
        let v = View::load(c, id, &today)?;
        if let Some(e) = v.items.get(&s(a.args, "item")).filter(|e| !crate::edit::decidable(e)) {
            let first: Vec<String> = e.waits.iter().map(|w| format!("{w} ({})", label(&env, &v, w))).collect();
            return Err(tell(if first.is_empty() { "There is no difference to decide in this item. Nothing was changed.".into() } else { format!("This item follows from others. First decide: {}. Nothing was changed.", first.join(", ")) }));
        }
    }
    Ok(Plan::quiet(move |c| {
        let out = Ed { c, env: &env, today: &today }.change(method, &args).map_err(explain)?;
        let said = if out["gone"] == true {
            "It was removed meanwhile, so nothing was changed. Read it again."
        } else if !out["conflict"].is_null() {
            "Nothing was changed: it is no longer what you read, or you sent no `ver`. `conflict` is what is there now. Read it again, and ask the person if theirs would be written over."
        } else {
            "Saved."
        };
        let mut out = out;
        out["filing"] = named(&store::filing(c, id)?);
        done(format!("{}. {said}", say(&f)), out)
    }))
}

fn touched(c: &Connection, id: i64) -> Out<String> {
    let mut k = store::kept(c, id)?;
    k.offers.clear();
    Ok(format!("{k:?}"))
}

fn filing_rows(a: &Asked, c: &Connection, f: &Filing) -> Out<Vec<(String, String)>> {
    let k = store::kept(c, f.id)?;
    let n = |n: usize| n.to_string();
    let values: usize = k.cells.values().map(std::collections::BTreeMap::len).sum();
    Ok(vec![
        (a.t("card.which", &[]), a.t("card.filing", &[("year", f.year().to_string())])),
        (a.t("card.with", &[]), a.t("card.values", &[("n", n(values)), ("m", n(k.meetings.len())), ("k", n(k.papers.len()))])),
    ])
}

fn card(a: &Asked, id: i64, env: Env, today: String) -> Out<Plan> {
    let c = a.db;
    let f = store::filing(c, id)?;
    let which = |text: String| vec![(a.t("card.filing", &[("year", f.year().to_string())]), String::new()), (a.t("card.which", &[]), text)];
    if a.tool == E_FILING {
        let rows = filing_rows(a, c, &f)?;
        return Ok(Plan::card(a.t("card.delete_filing", &[]), rows, &touched(c, id)?, move |c| done("The filing was removed.", Ed { c, env: &env, today: &today }.change("filing.delete", &json!({ "id": id }))?)));
    }
    if f.locked() {
        return Err(plugin_kit::rpc::user("error.locked"));
    }
    let v = View::load(c, id, &today)?;
    let row = a.args["row"].as_i64().unwrap_or_default();
    let none = || tell(format!("There is no such row in filing {id}. Nothing was changed. Read the rows again."));
    let gone = |list: &[Value]| list.iter().find(|x| x["id"] == row).cloned().ok_or_else(none);
    let (title, rows, touches, method, args) = match a.tool {
        E_VALUE => {
            let (item, side) = (s(a.args, "item"), s(a.args, "side"));
            let now = store::cell(c, id, &item, &side)?.ok_or_else(|| tell("There is no value there. Nothing was changed."))?;
            if a.args["ver"].as_i64().is_some_and(|n| n != now.ver) {
                return Err(tell(format!("It was changed since: the value is {} now, ver {}. Nothing was changed.", now.value, now.ver)));
            }
            let mut rows = which(format!("{} ({})", label(&env, &v, &item), a.t(&format!("side.{side}"), &[])));
            rows.push((a.t("card.value", &[]), commas(now.value)));
            ("clear_value", rows, format!("{now:?}"), "value.clear", json!({ "id": id, "item": item, "side": side, "ver": now.ver }))
        }
        E_TEXT => {
            let key = s(a.args, "key");
            let now = store::text(c, id, &key)?.ok_or_else(|| tell("That field is empty already. Nothing was changed."))?;
            if a.args["ver"].as_i64().is_some_and(|n| n != now.ver) {
                return Err(tell(format!("It was changed since: ver {} now. Read it again. Nothing was changed.", now.ver)));
            }
            let mut rows = which(a.t(&format!("text.{key}"), &[]));
            rows.push((a.t("card.value", &[]), crate::edit::cut(&now.value, 80)));
            ("clear_text", rows, format!("{now:?}"), "text.put", json!({ "id": id, "key": key, "value": "", "ver": now.ver }))
        }
        E_OFFICER => {
            let x = gone(&v.kept.officers)?;
            ("delete_officer", which(format!("{} {}", a.t(&format!("post.{}", s(&x, "post")), &[]), s(&x, "name"))), x.to_string(), "officer.delete", json!({ "id": id, "row": row }))
        }
        E_RECORD => {
            let x = gone(&v.kept.records)?;
            ("delete_record", which(format!("{} {}", s(&x, "day"), crate::edit::cut(&s(&x, "body"), 80))), x.to_string(), "record.delete", json!({ "id": id, "row": row }))
        }
        E_MEETING => {
            let x = store::meeting(c, id, row)?.ok_or_else(none)?;
            let text = format!("{} {} ({})", a.t(&format!("meeting.{}", x.kind), &[]), x.day, a.t(&format!("side.{}", x.side), &[]));
            ("delete_meeting", which(text), format!("{x:?}"), "meeting.delete", json!({ "id": id, "row": row }))
        }
        _ if a.action == "change_basis" => {
            let (kind, basis) = (s(a.args, "type"), s(a.args, "basis"));
            let now = store::table(c, id, &kind)?.ok_or_else(|| tell("The filing does not have this type. Nothing was changed."))?;
            if !business::bases(&kind).contains(&basis.as_str()) || now.basis == basis {
                return Err(tell(format!("`basis` must be another one of: {}. Nothing was changed.", business::bases(&kind).join(", "))));
            }
            let n = numbers(c, id, &kind)?;
            let mut rows = which(a.t(&format!("type.{kind}"), &[]));
            rows.push((a.t("card.from", &[]), a.t(&format!("basis.{}", now.basis), &[])));
            rows.push((a.t("card.to", &[]), a.t(&format!("basis.{basis}"), &[])));
            rows.push((a.t("card.emptied", &[]), n.to_string()));
            ("change_basis", rows, format!("{now:?}{:?}", v.kept.cells), "table.set", json!({ "id": id, "type": kind, "basis": basis, "ver": now.ver }))
        }
        _ => {
            let x = v.kept.businesses.iter().find(|b| b.id == row).ok_or_else(none)?;
            let cells: Vec<_> = v.kept.cells.iter().filter(|(k, _)| k.starts_with(&format!("biz.{row}."))).collect();
            let name = if x.name.is_empty() { a.t("item.unnamed", &[]) } else { x.name.clone() };
            let mut rows = which(name);
            rows.push((a.t("card.emptied", &[]), cells.iter().map(|x| x.1.len()).sum::<usize>().to_string()));
            ("delete_business", rows, format!("{x:?}{cells:?}"), "business.delete", json!({ "id": id, "row": row }))
        }
    };
    Ok(Plan::card(a.t(&format!("card.{title}"), &[]), rows, &touches, move |c| {
        let out = Ed { c, env: &env, today: &today }.change(method, &args).map_err(explain)?;
        done("Done.", out)
    }))
}
