//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first.
use crate::check::{self, Around};
use crate::data::{self, REPORT, Report, Ship};
use crate::label::label;
use crate::model::Kind;
use crate::store::{self, Change, Said};
use crate::value::{self, DAY};
use crate::{app, calc, files, inbox, mail, paper, read, sample, view};
use plugin_kit::rpc::{Fault, Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env, LANGS, Table, db};

const FIND: &str = "voyage_reports_find";
const EDIT: &str = "voyage_reports_edit";
const SHIPS: &str = "voyage_reports_ships";
const EDIT_SHIP: &str = "voyage_reports_edit_ship";
const TEMPLATES: &str = "voyage_reports_templates";
const EDIT_TEMPLATE: &str = "voyage_reports_edit_template";
const READ_TEXT: &str = "voyage_reports_read_text";
const MESSAGE: &str = "voyage_reports_message";
const VOYAGE: &str = "voyage_reports_voyage";
pub const LEGS: &str = "voyage_reports_legs";
const EXPORT: &str = "voyage_reports_export";
const SUGGEST: &str = "voyage_reports_suggest";
const SAMPLE: &str = "voyage_reports_sample";

/// Reports changed by one call.
const MOST: usize = 100;
/// Things named on a card.
const NAMED: usize = 5;
const MOST_LEGS: usize = 200;

/// Every table, and how the assistant gets at it.
pub const DATA: &[Table] = &[
    Table { name: "ships", reads: &[SHIPS], changes: &[EDIT_SHIP, SAMPLE], why: "" },
    Table { name: "templates", reads: &[TEMPLATES], changes: &[EDIT_TEMPLATE], why: "" },
    Table { name: "reports", reads: &[FIND, VOYAGE, LEGS], changes: &[EDIT, SAMPLE], why: "" },
    Table { name: "sends", reads: &[FIND], changes: &[EDIT], why: "" },
    Table { name: "files", reads: &[FIND], changes: &[EDIT], why: "" },
    Table { name: "counters", reads: &[], changes: &[], why: "Only the last count given to a report of each ship and period, so that no number comes twice." },
];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "Only tells an open screen to read again."),
    ("look", "Only remembers which ship the screen showed last."),
    ("ship.suggest", "The form's own help while a name is typed. A ship added without a short name gets the same one."),
    ("ship.number", "The form's own help while a form of numbers is typed. A ship names its next number once it is kept."),
    ("upload", "Pieces of a file the person picks on the screen."),
    ("file.add", "The person picks the file on the screen."),
    ("file.open", "Shows an attachment to the person. The names are in the report."),
    ("ports", "Help while a port is typed. A tool takes the name or the code of a port."),
    ("job.cancel", "Stops a reading the person is waiting for on the screen."),
    ("sample.text", "A made-up text to try the reading with."),
    ("sample.own", "Only for the question before the sample is removed. The card of the tool says the same."),
];

fn ids_prop(of: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": of })
}

fn day_prop(what: &str) -> Value {
    json!({ "type": "string", "description": format!("{what} YYYY-MM-DD, by the ship's clock.") })
}

fn kind_prop() -> Value {
    json!({ "type": "string", "enum": ["dep", "noon", "arr"], "description": "dep: departure, noon: noon, arr: arrival." })
}

fn lang_prop() -> Value {
    json!({ "type": "string", "enum": LANGS, "description": "Language of the text. Without it, the one set for the ship." })
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: FIND,
        does: "Reports of a ship. With `ship`: those that fit, the newest first, 100 at a time, with the number of things that keep each from being sent (`stops`). With `id`: one whole report, its values, counted \
               values, checks, empty required fields, the report before it, attachments and when it was sent. With `ship` and `sent`: what was marked as sent in the last three months, a row for each time, with how many of its reports were changed or deleted since. With `deleted`: the reports in the trash. With `fields`: every field a report can have, its type and unit.",
        reads: true,
        props: || {
            json!({
                "id": { "type": "integer", "description": "Of one report." },
                "ship": { "type": "integer", "description": "Id of a ship, from voyage_reports_ships." },
                "from": day_prop("First day."),
                "to": day_prop("Last day."),
                "kinds": { "type": "array", "items": { "type": "string", "enum": ["dep", "noon", "arr"] }, "description": "dep: departure, noon: noon, arr: arrival. Without it, all." },
                "q": { "type": "string", "description": "Part of a report number or a voyage number." },
                "unsent": { "type": "boolean", "description": "Only reports not sent yet, or changed since." },
                "offset": { "type": "integer", "minimum": 0, "description": "How many to pass over, for the next page." },
                "sent": { "type": "boolean" },
                "deleted": { "type": "boolean" },
                "fields": { "type": "boolean" },
            })
        },
        need: &[],
        covers: &["list", "report.open", "trash", "send.list", "send.past", "fields"],
    },
    Tool {
        name: SHIPS,
        does: "The ships, where each is, its next port and time of arrival, and whether today's noon report is there (`missing`, `before` noon, `draft`, `sent`, `got`). With `ship`: its settings and the voyage it is on.",
        reads: true,
        props: || json!({ "ship": { "type": "integer", "description": "Id of one ship." } }),
        need: &[],
        covers: &["state", "ship.page", "widget"],
    },
    Tool {
        name: TEMPLATES,
        does: "The mail templates and the names of the fields one can hold as {{name}}. With `subject` or `body`: what that template would write for a report, without keeping it.",
        reads: true,
        props: || {
            json!({
                "subject": { "type": "string" },
                "body": { "type": "string" },
                "report": { "type": "integer", "description": "Id of the report to try it with. Without it, the latest." },
            })
        },
        need: &[],
        covers: &["template.try"],
    },
    Tool {
        name: READ_TEXT,
        does: "Reads the values of a report out of a text, such as notes or a log. Nothing is kept: check the rows, then give them to `change` or `add` of voyage_reports_edit. With `received`: reads a mail that came \
               from a ship and says for each report in it whether it is new, changed or the same as the one kept here. Its `batch` goes to `receive` or `replace` of voyage_reports_edit.",
        reads: true,
        props: || {
            json!({
                "text": { "type": "string", "maxLength": 40000 },
                "ship": { "type": "integer", "description": "Id of the ship the text is about." },
                "kind": kind_prop(),
                "id": { "type": "integer", "description": "Id of the report the values are for. Without it, a new one." },
                "received": { "type": "boolean" },
            })
        },
        need: &["text"],
        covers: &["text.read", "inbox.read"],
    },
    Tool {
        name: MESSAGE,
        does: "Writes the mail that reports the given reports: address, subject and body. Nothing is sent: the person sends it from their own mail. `blocked`: reports left out, because something in them has to be put right first.",
        reads: true,
        props: || {
            json!({
                "ids": ids_prop("Of reports of one ship."),
                "lang": lang_prop(),
                "template": { "type": "integer", "description": "Id of a template. Without it, the ship's." },
                "human": { "type": "boolean", "description": "With the part for people. Without it, yes." },
                "data": { "type": "boolean", "description": "With the block this plugin reads at the other end. Without it, yes." },
            })
        },
        need: &["ids"],
        covers: &["message"],
    },
    Tool {
        name: VOYAGE,
        does: "One voyage added up: its legs with times, distances, speeds, slip, fuel and hours of the generators, and the totals. Without `first`: the voyages of the ship, the latest first.",
        reads: true,
        props: || {
            json!({
                "ship": { "type": "integer", "description": "Id of a ship." },
                "first": { "type": "integer", "description": "`first` of a voyage from this tool or voyage_reports_find." },
            })
        },
        need: &["ship"],
        covers: &["voyage", "voyages"],
    },
    Tool {
        name: LEGS,
        does: "Passages that departed between `from` and `to`, without samples, unfinished drafts and deleted reports: ports, UTC times, distance in miles, hours and fuel in tonnes. null: not known.",
        reads: true,
        props: || {
            json!({
                "from": day_prop("First day of departure."),
                "to": day_prop("Last day of departure, at most 366 days."),
                "ship": { "type": "string", "description": "Name of one ship." },
                "voyage_no": { "type": "string" },
            })
        },
        need: &["from", "to"],
        covers: &[],
    },
    Tool {
        name: EXPORT,
        does: "Writes a file: reports or a voyage as a document or a sheet, or (`what`: send) the file that carries reports, with their attachments or without, to another computer with this plugin. The answer names the files in the \
               plugin's data folder.",
        reads: true,
        props: || {
            json!({
                "what": { "type": "string", "enum": ["reports", "voyage", "send"] },
                "ids": ids_prop("Of reports, for reports and send."),
                "ship": { "type": "integer", "description": "Id of the ship, for voyage." },
                "first": { "type": "integer", "description": "`first` of the voyage, for voyage." },
                "format": { "type": "string", "enum": ["pdf", "xlsx", "html", "csv", "emission", "txt", "png"], "description": "Not for send. emission: a CSV of distance and fuel by leg." },
                "lang": lang_prop(),
                "template": { "type": "integer", "description": "For send: id of the mail template." },
                "attach": { "type": "boolean", "description": "For send: false leaves the attachments out, for a small file. The answer holds the size in bytes. Without it, yes." },
            })
        },
        need: &["what"],
        covers: &["export", "send.file"],
    },
    Tool {
        name: SUGGEST,
        does: "Drafts, never kept. remark: the remarks of report `id` in full sentences. why: what may have caused `check` of report `id`, with values that would clear it. template: a mail template made from `text`, an old mail.",
        reads: true,
        props: || {
            json!({
                "what": { "type": "string", "enum": ["remark", "why", "template"] },
                "id": { "type": "integer", "description": "Of a report, for remark and why." },
                "hint": { "type": "string", "description": "For remark: what to add." },
                "check": { "type": "string", "description": "For why: `id` of a check in the report." },
                "text": { "type": "string", "maxLength": 40000, "description": "For template." },
            })
        },
        need: &["what"],
        covers: &["remark", "why", "template.make"],
    },
];

/// One for each kind of thing that is changed, and one for the sample.
pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT,
        does: "Changes reports. Values are written as the screen shows them: times as 2026-12-31 12:00 by the ship's clock at the report's `offset` (UTC+9), positions as 34-12.5N, durations as 24:00, a port by its name or \
               code, fuel in tonnes as fuel.HFO.rob. voyage_reports_find with `fields` gives the names.",
        props: || {
            json!({
                "ids": ids_prop("Of reports."),
                "id": { "type": "integer", "description": "Of one report." },
                "ship": { "type": "integer", "description": "Id of a ship of the person's own." },
                "kind": kind_prop(),
                "values": { "type": "object", "description": "Field name to its new value. An empty text empties the field. Optional for `add`, and for `change` with `check`." },
                "check": { "type": "string", "description": "Optional: `id` of a check that is right as it is, so that it is not shown any more." },
                "accepted": { "type": "boolean", "description": "Optional, with `check`: false shows the check again." },
                "file": { "type": "integer", "description": "Id of an attachment of the report." },
                "batch": { "type": "string", "description": "From voyage_reports_read_text with `received`." },
                "picks": {
                    "type": "array", "minItems": 1, "maxItems": MOST,
                    "items": {
                        "type": "object",
                        "properties": {
                            "n": { "type": "integer", "description": "`n` of a row." },
                            "ship": { "type": ["integer", "null"], "description": "Id of the ship it is for. null: a new ship of the name in the row." },
                        },
                        "required": ["n"],
                        "additionalProperties": false,
                    },
                },
                "how": { "type": "string", "enum": ["text", "file"], "description": "Optional: how the person sent them." },
            })
        },
        acts: &[
            Act {
                name: "add",
                does: "Makes a report with what is known from the one before it, and `values`.",
                needs: &["ship", "kind", "values"],
                asks: false,
                covers: &["report.new", "report.save"],
            },
            Act { name: "change", does: "Changes fields of one report, or accepts one of its checks.", needs: &["id", "values", "check", "accepted"], asks: false, covers: &["report.accept"] },
            Act { name: "remove_file", does: "Removes an attachment of a report for good.", needs: &["id", "file"], asks: true, covers: &["file.remove"] },
            Act { name: "delete", does: "Moves reports to the trash, where they stay for 30 days.", needs: &["ids"], asks: false, covers: &["report.delete"] },
            Act { name: "restore", does: "Brings reports back from the trash.", needs: &["ids"], asks: false, covers: &["report.restore"] },
            Act { name: "receive", does: "Keeps new reports that came from a ship, and new attachments (`files`) of reports that are here.", needs: &["batch", "picks"], asks: false, covers: &["inbox.again", "inbox.save"] },
            Act { name: "replace", does: "Puts received reports in the place of the ones kept here. A report read out of words only changes the fields it names.", needs: &["batch", "picks"], asks: true, covers: &[] },
            Act { name: "mark_sent", does: "Marks reports as sent, after the person sent the mail. Refused when something in them has to be put right first.", needs: &["ids", "how"], asks: true, covers: &["send.mark"] },
            Act { name: "erase", does: "Erases reports in the trash for good.", needs: &["ids"], asks: true, covers: &["report.erase"] },
        ],
    },
    Edit {
        name: EDIT_SHIP,
        does: "Changes ships and their settings.",
        props: || {
            json!({
                "id": { "type": "integer", "description": "Of a ship." },
                "values": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "short": { "type": "string", "description": "2 to 8 letters and digits, the start of its report numbers." },
                        "company": { "type": "string", "description": "2 to 8 letters and digits, or empty." },
                        "imo": { "type": "string" },
                        "own": { "type": "boolean", "description": "true: reports are written here. false: they are received from the ship." },
                        "numbering": { "type": "string", "maxLength": 80, "description": "The form of its report numbers from the next new report on, usually {company}-{ship}-{YYYYMM}-{0000}. {company} and {ship} are the short names. One count, {000} to {000000}, and at most one date: {YYYYMM}, {YYMM}, {YYYY} or {YYYYMMDD}. Between them only letters, digits and - _ / . The count starts again at 1 when the date changes." },
                        "pitch": { "type": "string", "description": "Of the propeller, in metres." },
                        "fuels": { "type": "array", "items": { "type": "string" }, "maxItems": 6 },
                        "mail_to": { "type": "string" },
                        "mail_lang": { "type": "string", "enum": LANGS },
                        "template_id": { "type": ["integer", "null"] },
                        "master": { "type": "string" },
                        "chief": { "type": "string", "description": "Chief engineer." },
                        "author": { "type": "string", "description": "Who writes the reports." },
                    },
                    "additionalProperties": false,
                },
            })
        },
        acts: &[
            Act { name: "add", does: "Adds a ship. `name` is enough.", needs: &["values"], asks: false, covers: &["ship.save"] },
            Act { name: "change", does: "Changes settings of a ship.", needs: &["id", "values"], asks: false, covers: &[] },
            Act { name: "delete", does: "Deletes a ship with all its reports and files for good.", needs: &["id"], asks: true, covers: &["ship.delete"] },
        ],
    },
    Edit {
        name: EDIT_TEMPLATE,
        does: "Changes the mail templates. voyage_reports_templates gives the names a template can hold.",
        props: || {
            json!({
                "id": { "type": "integer", "description": "Of a template." },
                "values": {
                    "type": "object",
                    "properties": { "name": { "type": "string" }, "subject": { "type": "string" }, "body": { "type": "string", "maxLength": 20000 } },
                    "additionalProperties": false,
                },
            })
        },
        acts: &[
            Act { name: "add", does: "Adds a template.", needs: &["values"], asks: false, covers: &["template.save"] },
            Act { name: "change", does: "Changes a template. The answer holds what it was.", needs: &["id", "values"], asks: false, covers: &[] },
            Act { name: "delete", does: "Deletes a template. Ships that use it go back to the usual mail.", needs: &["id"], asks: true, covers: &["template.delete"] },
        ],
    },
    Edit {
        name: SAMPLE,
        does: "Two made-up ships with reports to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Adds them.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "clear", does: "Removes them with all their reports. The person's own ships stay.", needs: &[], asks: true, covers: &["sample.clear"] },
        ],
    },
];

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    explained(app, tool(app, name, args))
}

fn tool(app: &App, name: &str, args: &Value) -> Rpc {
    match name {
        FIND => find(app, args),
        SHIPS => {
            if let Some(id) = args["ship"].as_i64() {
                let page = view::ship_page(app, id)?;
                return done(format!("{} has {} reports.", s(&page["ship"], "name"), page["reports"]), page);
            }
            let (state, widget) = (view::state(app)?, view::widget(app)?);
            let missing: Vec<&str> = widget["noon"].as_array().into_iter().flatten().filter(|n| n["state"] == "missing").filter_map(|n| n["name"].as_str()).collect();
            let said = if missing.is_empty() { String::new() } else { format!(" No noon report today: {}.", missing.join(", ")) };
            done(format!("{} ships.{said}", state["ships"].as_array().map_or(0, Vec::len)), json!({ "ships": state["ships"], "arrivals": widget["eta"], "today": state["today"], "in_trash": state["trash"] }))
        }
        TEMPLATES => {
            if args["subject"].is_string() || args["body"].is_string() {
                return done("This is how it would read.", mail::try_template(app, args)?);
            }
            let c = app.db()?;
            let all: Vec<Value> = store::templates(&c)?.iter().map(store::Template::json).collect();
            done(format!("{} templates.", all.len()), json!({ "templates": all, "names": mail::slots() }))
        }
        READ_TEXT => {
            if args["received"].as_bool() == Some(true) {
                let read = inbox::read(app, args)?;
                return done(format!("{} reports in it.", read["rows"].as_array().map_or(0, Vec::len)), read);
            }
            if args["id"].is_null() && (args["ship"].is_null() || Kind::of(&s(args, "kind")).is_none()) {
                return Err(tell("Give `id` of a report, or `ship` and `kind` for a new one."));
            }
            let mut args = args.clone();
            if let Some(id) = args["id"].as_i64() {
                let r = data::report(&app.db()?, id)?;
                (args["ship"], args["kind"]) = (json!(r.ship_id), json!(r.kind.key()));
            }
            let read = read::text(app, &args)?;
            done(format!("{} values read. Nothing is kept yet.", read["rows"].as_array().map_or(0, Vec::len)), read)
        }
        MESSAGE => {
            let mail = mail::message(app, args)?;
            let blocked = mail["blocked"].as_array().map_or(0, Vec::len);
            done(if blocked > 0 { format!("Written without {blocked} reports that have to be put right first. Nothing is sent.") } else { "Written. Nothing is sent.".into() }, mail)
        }
        VOYAGE => voyage(app, args),
        LEGS => legs(app, args),
        EXPORT => {
            let out = if args["what"] == "send" { files::send_file(app, args)? } else { files::export(app, args)? };
            done("The file is written.", out)
        }
        SUGGEST => {
            let out = match args["what"].as_str() {
                Some("remark") => read::remark(app, args)?,
                Some("why") => read::why(app, args)?,
                Some("template") => read::template(app, args)?,
                _ => return Err(tell("`what` must be remark, why or template.")),
            };
            done("A draft. Nothing is kept.", out)
        }
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

/// A text of the screen says little to an assistant that cannot see it: the same in English, with what to do.
fn explained(app: &App, out: Rpc) -> Rpc {
    out.map_err(|f| if f.1.starts_with("error.") || f.1.starts_with("bad.") { tell(meaning(&app.env(), &f.1)) } else { f })
}

fn meaning(env: &Env, key: &str) -> String {
    match key {
        "error.gone" => format!("There is no such thing, or it is deleted. {FIND} and {SHIPS} give the ids there are."),
        "bad.number_count" => "The form needs one count, {000} to {000000}.".into(),
        "error.received" => "This report came from the ship and cannot be changed here. Ask the ship to send it again.".into(),
        "bad.field" => format!("This kind of report has no such field, or it follows from the departure report. {FIND} with `fields` gives the names."),
        _ => env.texts.t("en", key, &[]),
    }
}

fn find(app: &App, args: &Value) -> Rpc {
    if args["fields"].as_bool() == Some(true) {
        let mut all = view::fields();
        all["slots"].take();
        return done("Fuel fields are named fuel.<name>.<part>.", all);
    }
    if args["deleted"].as_bool() == Some(true) {
        let found = view::trash(app)?;
        return done(format!("{} reports in the trash.", found["rows"].as_array().map_or(0, Vec::len)), found);
    }
    if let Some(id) = args["id"].as_i64() {
        let c = app.db()?;
        let one = view::report(&c, &app.env(), &data::report(&c, id)?)?;
        let n = one["checks"].as_array().map_or(0, |all| all.iter().filter(|k| k["accepted"] != true).count());
        return done(format!("{}: {n} checks, {} empty required fields.", s(&one, "number"), one["missing"].as_array().map_or(0, Vec::len)), one);
    }
    if args["ship"].is_null() {
        return Err(tell(format!("Give `ship` or `id`. {SHIPS} gives the ids.")));
    }
    for k in ["from", "to"] {
        if args[k].as_str().is_some_and(|d| !d.is_empty() && value::day_of(d).is_none()) {
            return Err(tell(format!("`{k}` must be a day as YYYY-MM-DD.")));
        }
    }
    if args["sent"].as_bool() == Some(true) {
        let found = view::past_sends(app, args)?;
        return done(format!("Sent {} times in the last three months.", found["rows"].as_array().map_or(0, Vec::len)), found);
    }
    let found = view::list(app, args)?;
    done(format!("{} reports.", found["total"]), found)
}

fn voyage(app: &App, args: &Value) -> Rpc {
    let Some(first) = args["first"].as_i64() else {
        let all = view::voyages(app, args["ship"].as_i64().unwrap_or(0))?;
        return done(format!("{} voyages.", all["rows"].as_array().map_or(0, Vec::len)), all);
    };
    // The same numbers as the page, without its HTML.
    let page = paper::voyage(app, args)?;
    let v = calc::voyage(&app.db()?, first)?;
    let n = |v: Option<i64>, dec| v.map(|v| value::number_text(v, dec));
    let generators = paper::generators(&v);
    let hours = |all: Option<&Vec<Option<i64>>>| -> Map<String, Value> { generators.iter().flat_map(|g| g.keys.iter().zip(all.into_iter().flatten()).map(|(k, h)| (k.to_string(), json!(n(*h, 1))))).collect() };
    let legs: Vec<Value> = v
        .legs
        .iter()
        .enumerate()
        .map(|(i, l)| {
            json!({ "reports": l.dep.iter().chain(&l.noons).chain(&l.arr).map(|i| v.reports[*i].id).collect::<Vec<_>>(), "port_minutes": l.port_min, "sailing_minutes": l.sail_min, "run_minutes": l.run_min,
                "standby_minutes": l.sb_min, "anchor_minutes": l.anchor_min, "run_miles": n(l.run_dist, 1), "standby_miles": n(l.sb_dist, 1), "run_knots": n(l.run_speed, 2), "average_knots": n(l.avg_speed, 2),
                "engine_knots": n(l.engine_speed, 2), "rpm": n(l.rpm, 2), "slip_percent": n(l.slip, 2), "fuels": fuels(l),
                "generator_hours": hours(generators.as_ref().and_then(|g| g.legs.get(i))) })
        })
        .collect();
    let t = &v.total;
    let total = json!({ "port_minutes": t.port_min, "sailing_minutes": t.sail_min, "run_minutes": t.run_min, "standby_minutes": t.sb_min, "anchor_minutes": t.anchor_min, "run_miles": n(t.run_dist, 1),
        "standby_miles": n(t.sb_dist, 1), "run_knots": n(t.run_speed, 2), "average_knots": n(t.avg_speed, 2), "engine_knots": n(t.engine_speed, 2), "rpm": n(t.rpm, 2), "slip_percent": n(t.slip, 2), "legs_left_out": t.left_out,
        "generator_hours": hours(generators.as_ref().map(|g| &g.total)), "reports_without_generator_hours": generators.as_ref().map(|g| g.silent) });
    done(format!("Voyage {}: {} legs.", v.no, legs.len()), json!({ "voyage": page["voyage"], "legs": legs, "total": total, "unsent": page["unsent"], "running": v.running }))
}

fn tonnes(kg: Option<i64>) -> Value {
    json!(kg.map(|v| v as f64 / 1000.0))
}

fn fuels(l: &data::Leg) -> Vec<Value> {
    let one = |f: &data::LegFuel| {
        json!({ "name": f.name, "port": tonnes(f.port.all()), "sea": tonnes(f.sea.all()), "standby": tonnes(f.sb.all()), "received": tonnes(f.received), "rob": tonnes(f.rob) })
    };
    l.fuels.iter().map(one).collect()
}

/// UTC, for other plugins.
fn utc(t: Option<i64>) -> Option<String> {
    t.map(|t| format!("{}Z", value::time_text(t, 0).replace(' ', "T")))
}

fn legs(app: &App, args: &Value) -> Rpc {
    let (Some(from), Some(to)) = (value::day_of(&s(args, "from")), value::day_of(&s(args, "to"))) else {
        return Err(tell("`from` and `to` must be days as YYYY-MM-DD."));
    };
    if to < from || to - from >= 366 {
        return Err(tell("`to` must not be before `from`, and at most 366 days are counted."));
    }
    let c = app.db()?;
    let (name, no) = (s(args, "ship").to_lowercase(), s(args, "voyage_no").to_lowercase());
    let ships: Vec<Ship> = store::ships(&c)?.into_iter().filter(|s| !s.sample && (name.is_empty() || s.name.to_lowercase() == name)).collect();
    if ships.is_empty() && !name.is_empty() {
        return Err(tell(format!("There is no ship of that name. {SHIPS} gives the names.")));
    }
    let sql = format!(
        "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at BETWEEN ?2 AND ?3 AND kind = 'dep' AND status <> 'draft' AND sample = 0
         AND base_day BETWEEN ?4 AND ?5 AND (?6 = '' OR voyage_key = ?6) ORDER BY base_at, id LIMIT {}",
        MOST_LEGS + 1
    );
    let mut found: Vec<(&Ship, Report)> = vec![];
    for ship in &ships {
        let days = (value::day_text(from), value::day_text(to));
        let deps = db::all(&c, &sql, (ship.id, (from - 1) * DAY, (to + 2) * DAY, days.0, days.1, &no), Report::read)?;
        found.extend(deps.into_iter().map(|d| (ship, d)));
    }
    found.sort_by_key(|(_, d)| (d.base_at, d.id));
    let more = found.len() > MOST_LEGS;
    found.truncate(MOST_LEGS);
    let hours = |m: Option<i64>| m.map(|m| (m as f64 / 6.0).round() / 10.0);
    let port = |r: Option<&Report>, key: &str| r.and_then(|r| r.port(key)).map(|(code, name)| json!({ "code": code, "name": name }));
    let mut out = vec![];
    for (ship, dep) in &found {
        let v = calc::leg_from(&c, ship, dep)?;
        let Some(l) = v.legs.first() else { continue };
        let arr = l.arr.map(|i| &v.reports[i]);
        let bound = v.reports.iter().rev().find(|r| r.port("next_port").is_some());
        let dist = l.run_dist.zip(l.sb_dist).map(|(a, b)| (a + b) as f64 / 10.0);
        out.push(json!({ "id": dep.id, "ship": ship.name, "voyage_no": dep.text("voyage_no"), "from_port": port(Some(dep), "port"), "to_port": port(arr, "port").or_else(|| port(bound, "next_port")),
            "departed": utc(dep.num("last_line").or(dep.base_at)), "arrived": utc(arr.and_then(|a| a.num("first_line").or(a.base_at))), "distance_nm": dist, "sailing_hours": hours(l.sail_min), "port_hours": hours(l.port_min),
            "fuels": fuels(l) }));
    }
    done(format!("{} passages.", out.len()), json!({ "legs": out, "more": more }))
}

// ---------- changes ----------
fn values(args: &Value) -> Vec<Change> {
    args["values"].as_object().into_iter().flatten().map(|(k, v)| Change { key: k.clone(), from: None, to: plain(v) }).collect()
}

/// An assistant may write a number where the screen has a text.
fn plain(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.to_string()),
        v => v.clone(),
    }
}

/// Nothing is kept of a call with a wrong value.
fn refused(env: &Env, said: &Said, offset: Option<i64>) -> Out<()> {
    if said.errors.is_empty() {
        return Ok(());
    }
    let mut lines: Vec<String> = said.errors.iter().map(|(k, v)| format!("`{k}`: {}", meaning(env, v.as_str().unwrap_or_default()))).collect();
    if let Some(offset) = offset.filter(|_| said.errors.values().any(|v| v == "bad.time")) {
        lines.push(format!("Times are the ship's clock at {} (`offset`), without a zone. Turn times of another zone into it first.", value::offset_text(offset)));
    }
    Err(tell(format!("Nothing was kept. {}", lines.join(" "))))
}

fn some_ids(args: &Value) -> Out<Vec<i64>> {
    let ids = store::ids(args);
    if ids.is_empty() || ids.len() > MOST {
        return Err(tell(format!("`ids` must hold 1 to {MOST} ids from {FIND}. Nothing was changed.")));
    }
    Ok(ids)
}

fn listed(a: &Asked, mut lines: Vec<String>) -> String {
    let n = lines.len();
    if n > NAMED {
        lines.truncate(NAMED);
        lines.push(a.t("card.more", &[("n", (n - NAMED).to_string())]));
    }
    lines.join("\n")
}

/// All a report holds, to notice that it changed after the card was shown.
fn mark(r: &Report) -> (i64, String, i64, Option<i64>) {
    (r.id, Value::Object(r.fields.clone()).to_string(), r.edits, r.deleted_at)
}

fn named(r: &Report) -> String {
    r.base_at.map_or(r.number.clone(), |b| format!("{}  {}", r.number, value::time_text(b, r.offset())))
}

fn kept(c: &Connection, env: &Env, r: &Report, said: &str) -> Rpc {
    done(format!("{} {said}", r.number), view::report(c, env, r)?)
}

pub fn plan(a: &Asked) -> Out<Plan> {
    match a.tool {
        EDIT => reports(a),
        EDIT_SHIP => ship(a),
        EDIT_TEMPLATE => template(a),
        _ => sample_plan(a),
    }
    .map_err(|f| Fault(f.0, if f.1.starts_with("error.") || f.1.starts_with("bad.") { meaning(&a.app.env(), &f.1) } else { f.1 }))
}

fn reports(a: &Asked) -> Out<Plan> {
    let env = a.app.env();
    let id = a.args["id"].as_i64();
    match a.action {
        "add" => {
            let ship = a.args["ship"].as_i64().ok_or_else(|| tell(format!("`ship` must be an id from {SHIPS}.")))?;
            let kind = Kind::of(&s(a.args, "kind")).ok_or_else(|| tell("`kind` must be dep, noon or arr."))?;
            let changes = values(a.args);
            Ok(Plan::quiet(move |c| {
                let (r, said) = store::save(c, None, ship, kind, &changes).map_err(|f| tell(meaning(&env, &f.1)))?;
                refused(&env, &said, Some(r.offset()))?;
                kept(c, &env, &r, "is made.")
            }))
        }
        "change" => {
            let id = id.ok_or_else(|| tell(format!("`id` must be the id of a report from {FIND}.")))?;
            let (changes, check, on) = (values(a.args), s(a.args, "check"), a.args["accepted"].as_bool().unwrap_or(true));
            if changes.is_empty() && check.is_empty() {
                return Err(tell("Give `values` or `check`. Nothing was changed."));
            }
            Ok(Plan::quiet(move |c| {
                let was = data::report(c, id).map_err(|f| tell(meaning(&env, &f.1)))?;
                let (_, said) = store::save(c, Some(id), 0, was.kind, &changes).map_err(|f| tell(meaning(&env, &f.1)))?;
                refused(&env, &said, Some(was.offset()))?;
                if !check.is_empty() {
                    store::accept(c, id, &check, on).map_err(|_| tell(format!("The report has no check `{check}` that can be accepted. Nothing was changed.")))?;
                }
                kept(c, &env, &data::report(c, id)?, "is changed.")
            }))
        }
        "remove_file" => {
            let (ship, r) = store::writable(a.db, id.unwrap_or(0))?;
            let f = store::file(a.db, a.args["file"].as_i64().unwrap_or(0))?;
            if f.report != r.id {
                return Err(tell("The report has no such attachment. Nothing was changed."));
            }
            let rows = vec![(a.t("card.ship", &[]), ship.name), (a.t("card.reports", &[]), named(&r)), (a.t("card.file", &[]), f.name.clone())];
            Ok(Plan::card(a.t("card.remove_file", &[]), rows, &(r.id, f.id), move |c| {
                let path = store::remove_file(c, f.id)?;
                store::remove_files(c, &[path]);
                kept(c, &env, &data::report(c, r.id)?, "has one attachment less.")
            }))
        }
        "delete" | "restore" => {
            let (ids, on) = (some_ids(a.args)?, a.action == "delete");
            for id in &ids {
                data::report(a.db, *id)?;
            }
            Ok(Plan::quiet(move |c| {
                let n = store::set_deleted(c, &ids, on)?;
                done(format!("{n} reports {}.", if on { "moved to the trash" } else { "brought back" }), json!({ "n": n }))
            }))
        }
        "receive" | "replace" => received(a),
        "mark_sent" => {
            let ids = some_ids(a.args)?;
            let mut found = vec![];
            let mut ship = None;
            for id in &ids {
                let (s, r) = store::writable(a.db, *id)?;
                let around = Around::of(a.db, &s, &r)?;
                let wrong: Vec<String> = check::all(a.db, &around)?.iter().filter(|k| k.stop).map(|k| k.text(&env, r.kind)).chain(around.missing().iter().map(|k| format!("`{k}` is empty"))).collect();
                if !wrong.is_empty() {
                    return Err(tell(format!("{} has to be put right first: {}. Nothing was marked.", r.number, wrong.join("; "))));
                }
                ship.get_or_insert(s);
                found.push(r);
            }
            let to = ship.map(|s| s.mail_to).unwrap_or_default();
            let how = s(a.args, "how");
            let rows = vec![
                (a.t("card.reports", &[]), listed(a, found.iter().map(named).collect())),
                (a.t("card.to", &[]), if to.is_empty() { a.t("card.no_to", &[]) } else { to.clone() }),
            ];
            let touches = (to, found.iter().map(mark).collect::<Vec<_>>());
            Ok(Plan::card(a.t("card.mark_sent", &[]), rows, &touches, move |c| {
                let n = app::mark(c, &ids, &how, None)?;
                done(format!("{n} reports marked as sent."), json!({ "n": n }))
            }))
        }
        _ => {
            let ids = some_ids(a.args)?;
            let found = ids.iter().map(|id| data::report(a.db, *id)).collect::<Out<Vec<_>>>()?;
            if let Some(r) = found.iter().find(|r| r.deleted_at.is_none()) {
                return Err(tell(format!("{} is not in the trash. Use `delete` first. Nothing was erased.", r.number)));
            }
            let rows = vec![(a.t("card.count", &[]), found.len().to_string()), (a.t("card.reports", &[]), listed(a, found.iter().map(named).collect()))];
            Ok(Plan::card(a.t("card.erase", &[]), rows, &found.iter().map(mark).collect::<Vec<_>>(), move |c| {
                let (n, paths) = store::erase(c, &ids)?;
                store::remove_files(c, &paths);
                done(format!("{n} reports erased."), json!({ "n": n }))
            }))
        }
    }
}

fn received(a: &Asked) -> Out<Plan> {
    let env = a.app.env();
    let mut rows = inbox::items(a.app, &s(a.args, "batch")).map_err(|_| tell(format!("There is no such batch any more. Read the text again with {READ_TEXT}. Nothing was kept.")))?;
    let replace = a.action == "replace";
    let (mut lines, mut found, mut picks) = (vec![], vec![], vec![]);
    for p in a.args["picks"].as_array().into_iter().flatten() {
        let n = p["n"].as_u64().unwrap_or(u64::MAX) as usize;
        let all = rows.len();
        let row = rows.get_mut(n).ok_or_else(|| tell(format!("The batch has no such row. It has {all}, from 0 on. Nothing was kept.")))?;
        if !p["ship"].is_null() {
            // The ship that was named decides whether the report is here already, and whether a card is asked for.
            *row = inbox::again(a.app, &json!({ "batch": a.args["batch"], "n": n, "ship": p["ship"] }))?;
        }
        let named = [s(row, "number"), s(&row["ship"], "name")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        if replace == (row["state"] == "new" || row["state"] == "files") {
            return Err(tell(if replace {
                format!("{named} is new, or only its attachments are. Use `receive`. Nothing was kept.")
            } else {
                format!("{named} is {}. Use `replace` to put it in the place of the one kept here. Nothing was kept.", if row["state"] == "own" { "of a ship that writes its reports here" } else { "here already" })
            }));
        }
        let kind = Kind::of(&s(row, "kind")).unwrap_or(Kind::Noon);
        let fields: Vec<String> = row["diff"].as_array().into_iter().flatten().filter_map(|d| d["key"].as_str()).map(|k| label(&env, a.lang, kind, k)).collect();
        lines.push(if fields.is_empty() { named } else { format!("{named}: {}", fields.join(", ")) });
        found.push(row.to_string());
        let ship = if p["ship"].is_null() { &row["ship"]["id"] } else { &p["ship"] };
        picks.push(json!({ "n": n, "ship": ship, "replace": replace }));
    }
    let args = json!({ "batch": a.args["batch"], "picks": picks });
    let work = move |c: &Connection| {
        let kept = inbox::keep(c, &env, &args)?;
        done(format!("{} reports kept.", kept["n"]), kept)
    };
    if replace { Ok(Plan::card(a.t("card.replace", &[]), vec![(a.t("card.fields", &[]), listed(a, lines))], &found, work)) } else { Ok(Plan::quiet(work)) }
}

fn ship(a: &Asked) -> Out<Plan> {
    let env = a.app.env();
    if a.action == "delete" {
        let ship = data::ship(a.db, a.args["id"].as_i64().unwrap_or(0))?;
        let n = db::count(a.db, "SELECT count(*) FROM reports WHERE ship_id = ?1", [ship.id])?;
        let rows = vec![(a.t("card.ship", &[]), ship.name.clone()), (a.t("card.count", &[]), n.to_string())];
        let id = ship.id;
        return Ok(Plan::card(a.t("card.delete_ship", &[]), rows, &(ship, n), move |c| {
            let paths = store::delete_ship(c, id)?;
            store::remove_files(c, &paths);
            done("The ship is deleted.", json!({ "reports": n }))
        }));
    }
    let id = if a.action == "change" { Some(a.args["id"].as_i64().ok_or_else(|| tell(format!("`id` must be the id of a ship from {SHIPS}.")))?) } else { None };
    let changes = values(a.args);
    if changes.is_empty() {
        return Err(tell("`values` is empty. Nothing was changed."));
    }
    Ok(Plan::quiet(move |c| {
        let (id, said) = store::save_ship(c, id, &changes).map_err(|f| tell(meaning(&env, &f.1)))?;
        refused(&env, &said, None)?;
        let ship = data::ship(c, id.unwrap_or(0))?;
        let mut kept = view::ship(&ship, Some(store::fuels_used(c, &ship)?));
        kept["next_number"] = json!(crate::number::ahead(c, &ship, store::ship_day(c, ship.id)?)?.2);
        done(format!("{} is kept.", ship.name), kept)
    }))
}

fn template(a: &Asked) -> Out<Plan> {
    let env = a.app.env();
    if a.action == "delete" {
        let t = store::template(a.db, a.args["id"].as_i64().unwrap_or(0))?;
        let ships: Vec<String> = store::ships(a.db)?.into_iter().filter(|s| s.template_id == Some(t.id)).map(|s| s.name).collect();
        let mut rows = vec![(a.t("card.template", &[]), t.name.clone())];
        if !ships.is_empty() {
            rows.push((a.t("card.used_by", &[]), listed(a, ships)));
        }
        return Ok(Plan::card(a.t("card.delete_template", &[]), rows, &t.clone(), move |c| {
            store::delete_template(c, t.id)?;
            done("The template is deleted.", json!({ "was": t.json() }))
        }));
    }
    let mut args = Value::Object(a.args["values"].as_object().cloned().unwrap_or_else(Map::new));
    let was = if a.action == "change" {
        let t = store::template(a.db, a.args["id"].as_i64().unwrap_or(0))?;
        args["id"] = json!(t.id);
        Some(t.json())
    } else {
        None
    };
    Ok(Plan::quiet(move |c| {
        let (t, _) = store::save_template(c, &args).map_err(|f| {
            let names = mail::unknown(&s(&args, "subject"), &s(&args, "body"));
            tell(if f.1 == "bad.template_field" { format!("There are no fields {}. {TEMPLATES} gives the names. Nothing was kept.", names.join(", ")) } else { meaning(&env, &f.1) })
        })?;
        done(format!("{} is kept.", t.name), json!({ "template": t.json(), "was": was }))
    }))
}

fn sample_plan(a: &Asked) -> Out<Plan> {
    if a.action == "load" {
        let env = a.app.env();
        return Ok(Plan::quiet(move |c| {
            let added = sample::load(c, &env)?;
            done(if added { "Two made-up ships are added." } else { "The sample is there already." }, json!({ "added": added }))
        }));
    }
    let n = db::count(a.db, "SELECT count(*) FROM reports r JOIN ships s ON s.id = r.ship_id WHERE s.sample = 1", [])?;
    if db::count(a.db, "SELECT count(*) FROM ships WHERE sample = 1", [])? == 0 {
        return Err(tell("There is no sample to remove."));
    }
    let own = sample::own_reports(a.db)?;
    let mut rows = vec![(a.t("card.count", &[]), n.to_string())];
    if own > 0 {
        rows.push((a.t("card.own_count", &[]), own.to_string()));
    }
    Ok(Plan::card(a.t("card.clear_sample", &[]), rows, &(n, own), |c| {
        let (n, paths) = sample::clear(c)?;
        store::remove_files(c, &paths);
        done("The sample is removed.", json!({ "reports": n }))
    }))
}

