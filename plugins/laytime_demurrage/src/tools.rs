//! What an assistant can do here: the same work as the screen, through `app::change`, with answers in words it can use.
use crate::doc::{BEGINS, TERMS, TIMES, list, port, text};
use crate::edit;
use crate::num::{day_of, dhm, money};
use crate::{app, clause, holidays, import, paper, store, view};
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};
use plugin_kit::{App, Env, Table};

/// Rows of a timetable in one answer.
const MOST_ROWS: usize = 300;
const MOST_LISTED: usize = 50;

// ---------- schemas

fn s(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn n(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn pick(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn many(of: Value, about: &str) -> Value {
    json!({ "type": "array", "items": of, "description": about })
}

fn object(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn calc() -> Value {
    n("Id of the calculation, from laytime_list")
}

fn at_port() -> Value {
    s("Id of the port inside the calculation, such as `p1`, from laytime_read")
}

const WHEN: &str = "`YYYY-MM-DD HH:MM` on the clock of the port. Midnight at the end of a day is 00:00 of the next day";

fn record_schema() -> Value {
    object(
        json!({ "kind": pick(&["stop", "delay", "work"], "stop: work stood still, counts 0% by default. delay: slowed down, 50%. work: cargo work, 100%"), "from": s(WHEN), "to": s(WHEN),
            "pct": n("How many percent of the time counts, 0 to 100, when it is not the default"), "why": s("The reason, such as `Rain`"), "quote": s("The line of the port log it comes from") }),
        &["kind", "from", "to"],
    )
}

fn fields_about() -> String {
    format!(
        "Fields by path. Of the calculation: name, vessel, voyage, party, role (charterer or owner: what the party is), cp_date, currency, once (once on demurrage always on demurrage), round (none, up, down: used time to the hour), minute (up, half, down: allowed time to the minute), cap, agreed_dem, agreed_des, agreed_note, note, note_on, clause, show (dhm or days), \
         tiers (a list of {{days, dem, des}}, the last with days null). Of a port, as `port/<id>/<field>`: name, kind (load or dis), country, tz (+09:00), cargo, qty, unit, rate (tons a day), dem, des (money a day), half (despatch is half of demurrage; these three of a port in a pool are kept in its pool), allowed (minutes, instead of qty and rate), \
         term ({{\"key\": one of {}}} or {{\"term\": id of one of the person's own}}), uu (none, all, half, own: how much of the work in excluded periods counts), uu_pct, begin ({}), {}, note, note_on. For the estimate `port/<id>/est/<field>`: rate, by (const or count), const, holidays, worked, uncounted, margin. Of a pool, as `pool/<id>/<field>`: name, way, dem, half, des. \
         Numbers are plain text such as \"12000.50\", times `YYYY-MM-DD HH:MM`, and null empties a field.",
        TERMS.iter().map(|t| t.0).collect::<Vec<_>>().join(", "),
        BEGINS.join(", "),
        TIMES.join(", ")
    )
}

fn parts_schema() -> Value {
    let time = object(json!({ "key": pick(TIMES, "Which of the five times"), "at": s(WHEN) }), &["key", "at"]);
    many(object(json!({ "port": at_port(), "times": many(time, "Times of the port"), "records": many(record_schema(), "What happened") }), &["port"]), "What to put in, port by port: the lines of laytime_import_read that are right")
}

// ---------- the list

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "laytime_list",
        does: "Finds laytime calculations by ship, voyage, party or name, the last changed first. With `running`, only those where the ship is still in port, with the time demurrage began or will begin.",
        reads: true,
        props: || json!({ "q": s("Words to look for"), "running": flag("Only ships still in port") }),
        need: &[],
        covers: &["list", "running"],
    },
    Tool {
        name: "laytime_read",
        does: "One calculation in full: conditions, times, records, the timetable with what counted, overlaps, the result and the estimate. With `paper`, also the letterhead and settings of the statement.",
        reads: true,
        props: || {
            json!({ "id": calc(), "port": s("Only the timetable of this port"), "from": s("Only timetable rows that end after this time, `YYYY-MM-DD HH:MM`"), "paper": flag("Also the settings of the statement") })
        },
        need: &["id"],
        covers: &["open", "paper"],
    },
    Tool {
        name: "laytime_results",
        does: "Settled demurrage and despatch of the calculations whose last port ended between two dates, both included. Amounts are in the smallest unit of the currency (cents), and are the agreed amount when there is one. Samples, ships still in port and zero amounts are left out.",
        reads: true,
        props: || json!({ "from": s("First day, YYYY-MM-DD"), "to": s("Last day, YYYY-MM-DD, at most 366 days on") }),
        need: &["from", "to"],
        covers: &[],
    },
    Tool { name: "laytime_term_list", does: "The person's own laytime terms, with the minutes of the week from Monday 00:00 that each leaves out.", reads: true, props: || json!({}), need: &[], covers: &["terms"] },
    Tool {
        name: "laytime_import_read",
        does: "Reads the text of a port log (statement of facts) into times and records, each with the line it comes from and a doubt where there is one. Saves nothing. Look at the lines with the person, then give the right ones to laytime_import.",
        reads: true,
        props: || json!({ "id": calc(), "port": at_port(), "text": s("The port log, one event on a line") }),
        need: &["id", "port", "text"],
        covers: &["import.read"],
    },
    Tool {
        name: "laytime_clause",
        does: "Works with the laytime clause of the charter party.\n- `read`: finds the conditions in `text`, each with the words it rests on. Saves nothing.\n- `apply`: puts the chosen `fields` of `read` into the calculation and keeps the text.\n\
            - `advise`: proposes, from the kept clause, how many percent of each stoppage counts, and what that changes in money. Saves nothing.\n- `apply_advice`: sets the chosen percentages in `rows`.\nWhat is applied can be taken back with laytime_undo.",
        reads: false,
        props: || {
            json!({ "action": pick(&["read", "apply", "advise", "apply_advice"], "What to do"), "id": calc(), "port": at_port(), "text": s("The clause, for `read` and `apply`"), "v": n("The `v` of the answer the choice was made from, for `apply` and `apply_advice`"),
                "fields": many(object(json!({ "at": s("The path of the field, as `read` gave it"), "value": { "description": "The value, as `read` gave it" } }), &["at", "value"]), "For `apply`"),
                "rows": many(object(json!({ "record": s("The `record` of the row, as `advise` gave it"), "pct": n("0 to 100") }), &["record", "pct"]), "For `apply_advice`") })
        },
        need: &["action", "id", "port"],
        covers: &["clause.read", "clause.apply", "advice.read", "advice.apply"],
    },
    Tool {
        name: "laytime_holidays",
        does: "Public holidays of a port, which its term leaves out.\n- `load`: gets those of a `country` in the time in port from the internet.\n- `set`: adds or changes the given `days` and takes away those in `remove`. The other days stay.\nCan be taken back with laytime_undo.",
        reads: false,
        props: || {
            json!({ "action": pick(&["load", "set"], "What to do"), "id": calc(), "port": at_port(), "country": s("Two letters, such as KR, for `load`"),
                "days": many(object(json!({ "date": s("YYYY-MM-DD"), "name": s("What the day is called"), "on": flag("Whether the day is left out of laytime. True when not given") }), &["date"]), "For `set`"),
                "remove": many(s("YYYY-MM-DD"), "For `set`: days to take off the list") })
        },
        need: &["action", "id", "port"],
        covers: &["holidays.load", "holidays.set"],
    },
];

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}

const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: "laytime_save",
        does: "Makes and changes laytime calculations, their ports and pools. Every call is one step of laytime_undo. Optional arguments may be left out.",
        props: || {
            json!({ "id": calc(), "fields": { "type": "object", "description": fields_about() }, "per": pick(&["day", "hour"], "What the rates in `fields` are for. Day when not given"), "port": at_port(), "kind": pick(&["load", "dis"], "Loading or discharging"),
                "name": s("Name of the port or pool"), "position": n("New place of the port among all ports, from 1"), "pool": s("Id of the pool, such as `g3`. For move_port an empty text takes the port out of its pool"), "ports": many(s("Port id"), "All ports of the pool"),
                "way": pick(&["port", "average", "reversible"], "port: each by itself. average: time saved in one port is set off against another. reversible: one laytime for all. A pool is average or reversible"),
                "dem": s("Demurrage a day of the pool"), "des": s("Despatch a day of the pool"), "half": flag("Despatch is half of demurrage") })
        },
        acts: &[
            act("create", "a new calculation with one loading port `p1`. `fields` may hold its fields too, as `port/p1/<field>`.", &["fields"], &["create"]),
            act("set", "changes `fields` of a calculation, its ports, pools or estimate.", &["id", "fields", "per"], &["save"]),
            act("copy", "a copy without the agreed amount.", &["id"], &["copy"]),
            act("add_port", "one more port with the terms and rates of the last one. `pool` is optional.", &["id", "kind", "name", "pool"], &["port.add"]),
            act("move_port", "another `position`, or in or out of a `pool`.", &["id", "port", "position", "pool"], &["port.move"]),
            act("pool", "makes a pool of `ports`, or changes the one named by `pool`.", &["id", "pool", "name", "way", "ports", "dem", "des", "half"], &["pool.save"]),
            act("delete_pool", "takes a pool apart. Its ports stay.", &["id", "pool"], &["pool.delete"]),
            act("way", "settles all ports of the calculation in one `way`.", &["id", "way"], &["way"]),
        ],
    },
    Edit {
        name: "laytime_records",
        does: "Records of what happened in port: stoppages, delays and work. Can be taken back with laytime_undo.",
        props: || {
            json!({ "id": calc(), "port": at_port(), "records": many(record_schema(), "New records"), "record": s("Id of the record, such as `r4`"), "kind": pick(&["stop", "delay", "work"], "Kind of record"), "from": s(WHEN), "to": s(WHEN),
                "pct": n("How many percent of the time counts"), "why": s("The reason"), "ids": many(s("Record id"), "Records to delete") })
        },
        acts: &[
            act("add", "puts `records` in.", &["id", "port", "records"], &["record.save"]),
            act("change", "changes what is given of one `record`.", &["id", "port", "record", "kind", "from", "to", "pct", "why"], &["record.save"]),
            act("delete", "deletes the records in `ids`.", &["id", "port", "ids"], &["record.delete"]),
            act("clean", "deletes records and changed rows outside the time in port or without a length, of one `port` or of all.", &["id", "port"], &["record.clean"]),
        ],
    },
    Edit {
        name: "laytime_rows",
        does: "Rows of the timetable, for what the records do not say. `from`, `to` and `pct` name the row as laytime_read gives it. Can be taken back with laytime_undo.",
        props: || {
            json!({ "id": calc(), "port": at_port(), "from": s(WHEN), "to": s(WHEN), "pct": n("Percent of the row now"), "new_to": s("Where the row ends instead. At most midnight"), "new_pct": n("Percent that counts, 0 to 100"), "why": s("The reason"), "at": s("The time to cut at, inside the row") })
        },
        acts: &[
            act("set", "changes `new_pct`, `why` or `new_to` of a row.", &["id", "port", "from", "to", "pct", "new_to", "new_pct", "why"], &["row.set"]),
            act("split", "cuts a row in two at `at`.", &["id", "port", "from", "to", "pct", "at"], &["row.split"]),
            act("merge", "joins a row to the one above, which decides percent and reason.", &["id", "port", "from", "to", "pct"], &["row.merge"]),
            act("reset", "takes away percentages set by hand, of one `port` or of all. Reasons stay.", &["id", "port"], &["rows.reset"]),
        ],
    },
    Edit {
        name: "laytime_import",
        does: "Puts lines of a port log into a calculation, after laytime_import_read. Can be taken back with laytime_undo.",
        props: || json!({ "id": calc(), "v": n("The `v` laytime_import_read gave"), "parts": parts_schema() }),
        acts: &[
            act("add", "adds them and skips records that are there already.", &["id", "v", "parts"], &["import.apply"]),
            asking("replace", "deletes all records and changed rows of these ports first.", &["id", "v", "parts"], &["import.apply"]),
        ],
    },
    Edit {
        name: "laytime_terms",
        does: "The person's own laytime terms. A calculation keeps a copy, so changes here do not touch it.",
        props: || {
            json!({ "term": n("Id of the term, from laytime_term_list"), "name": s("Name of the term"), "windows": many(json!({ "type": "array", "items": { "type": "integer" } }), "1 to 7 pairs [from, to] in minutes of the week from Monday 00:00 (0 to 10080) that do not count. From greater than to goes over the end of the week"),
                "holidays": flag("Whether holidays are left out too"), "terms": many(n("Term id"), "Terms to delete") })
        },
        acts: &[
            act("save", "a new term, or with `term` a change of one.", &["term", "name", "windows", "holidays"], &["term.save"]),
            asking("delete", "deletes `terms` for good.", &["terms"], &["term.delete"]),
        ],
    },
    Edit {
        name: "laytime_undo",
        does: "Goes back through the last 50 changes of a calculation, whoever made them.",
        props: || json!({ "id": calc() }),
        acts: &[act("undo", "takes the last change back.", &["id"], &["undo"]), act("redo", "puts back what was undone.", &["id"], &["redo"])],
    },
    Edit {
        name: "laytime_paper",
        does: "The laytime statement for the other party. Its letterhead and settings are the same for all calculations.",
        props: || {
            json!({ "id": calc(), "settings": object(json!({ "head": many(s("A line"), "Company name and up to three lines under it"), "mark": s("Watermark"), "lang": pick(&plugin_kit::LANGS, "Language of the statement"),
                "sign_height": n("Height of the signature in points, 10 to 200"), "sign_side": pick(&["left", "center", "right"], "Where the signature stands"), "sign_pages": pick(&["all", "last"], "Pages with the signature"),
                "note": flag("Put the note of the calculation in"), "notes": flag("Put the notes of the ports in"), "agreed": flag("Put the agreed amount in") }), &[]) })
        },
        acts: &[
            act("set", "changes the given `settings`.", &["id", "settings"], &["paper.set"]),
            act("make", "makes the PDF and gives it to the person.", &["id"], &["paper.save"]),
            asking("clear", "deletes letterhead, pictures and watermark for good.", &[], &["paper.clear"]),
        ],
    },
    Edit {
        name: "laytime_sample",
        does: "Three made-up calculations to try the plugin with.",
        props: || json!({}),
        acts: &[act("load", "puts them in.", &[], &["sample.load"]), asking("clear", "deletes them.", &[], &["sample.clear"])],
    },
    Edit {
        name: "laytime_delete",
        does: "Deletes calculations or a port.",
        props: || json!({ "ids": many(n("Calculation id"), "Calculations to delete"), "id": calc(), "port": at_port() }),
        acts: &[
            asking("calculation", "deletes the calculations in `ids` with their history, for good.", &["ids"], &["delete"]),
            asking("port", "deletes a `port` of a calculation with its times and records. laytime_undo brings it back.", &["id", "port"], &["port.delete"]),
        ],
    },
];

const CHANGES: &[&str] = &["laytime_save", "laytime_records", "laytime_rows", "laytime_import", "laytime_clause", "laytime_holidays", "laytime_undo", "laytime_sample", "laytime_delete"];

pub const DATA: &[Table] = &[
    Table { name: "calcs", reads: &["laytime_list", "laytime_read", "laytime_results"], changes: CHANGES, why: "" },
    Table { name: "history", reads: &["laytime_read"], changes: CHANGES, why: "" },
    Table { name: "terms", reads: &["laytime_term_list"], changes: &["laytime_terms"], why: "" },
    Table { name: "holidays", reads: &[], changes: &["laytime_holidays"], why: "Answers of the holiday service, kept for 30 days. The days of a port stand in its calculation, which laytime_read shows." },
    Table { name: "pictures", reads: &["laytime_read"], changes: &["laytime_paper"], why: "" },
    Table { name: "settings", reads: &["laytime_read"], changes: &["laytime_paper"], why: "" },
];

// ---------- words

/// Errors are locale keys for the screen. An assistant gets a sentence that says what to do.
fn plain(f: Fault) -> Fault {
    let Some(key) = f.1.strip_prefix("error.").filter(|_| f.0 == USER_ERROR) else { return f };
    tell(match key {
        "gone" => "There is no such calculation, port or pool any more. Look it up with laytime_list or laytime_read.",
        "changed" => "That row, record or term is not there as given. Read the calculation again with laytime_read.",
        "stale" => "The calculation changed since it was read. Read it again and use the new `v`.",
        "no_ai" => "The model did not answer. Try again later, or set the fields with laytime_save.",
        "nothing" => "A name or text that is needed is empty.",
        "nothing_undo" => "There is nothing to go back to in that direction.",
        "too_long" => "The text is too long.",
        "date" => "A date or time is not right. Use `YYYY-MM-DD HH:MM`.",
        "number" => "A number is not right. Use plain text such as \"12000.50\", with at most four decimals.",
        "rate" => "The loading or discharging rate must be above zero.",
        "negative" => "Numbers must not be below zero.",
        "pct" => "A percentage is a whole number from 0 to 100.",
        "kind" => "The kind of a record is stop, delay or work.",
        "end_before" => "The end is before the start.",
        "row_end" => "A row can end at midnight at the latest, and before the end of the next row.",
        "row_split" => "`at` must be inside the row.",
        "row_first" => "The first row has none above it to join.",
        "worked" => "More worked holidays than holidays.",
        "both" => "Set either agreed_dem or agreed_des, and the other one to null.",
        "last_port" => "A calculation needs at least one port.",
        "pool_ports" => "A pool needs at least one port.",
        "windows" => "`windows` needs 1 to 7 pairs of minutes from 0 to 10080.",
        "limit_calcs" => "There are 2,000 calculations already, which is the most.",
        "limit_ports" => "A calculation has at most 20 ports.",
        "limit_records" => "A port has at most 500 records.",
        "limit_days" => "The time in port can be at most 400 days.",
        "country" => "There are no holidays for this country code. Add the days with the action `set`.",
        "storage" => "It could not be saved on this computer.",
        _ => "It did not work.",
    })
}

fn time(cm: i64) -> String {
    let (d, h, m) = dhm(cm.abs());
    format!("{d}d {h:02}:{m:02}")
}

fn cash(b: &Value, n: i64) -> String {
    format!("{} {}", text(b, "currency"), money(n, b["digits"].as_u64().unwrap_or(2) as u32))
}

/// The result in one sentence.
fn verdict(b: &Value) -> String {
    let spent = match (b["used"].as_i64(), b["allowed"].as_i64()) {
        (Some(u), Some(a)) => format!("used {} of {} allowed", time(u), time(a)),
        (_, Some(a)) => format!("{} allowed", time(a)),
        _ => String::new(),
    };
    let end = match (text(b, "kind"), b["amount"].as_i64()) {
        ("demurrage", Some(n)) => format!("demurrage {} from the charterer to the owner", cash(b, n)),
        ("despatch", Some(n)) => format!("despatch {} from the owner to the charterer", cash(b, n)),
        ("even", _) => "nothing to pay".into(),
        _ => match text(b, "problem") {
            "running" => match (b["dem_at"].as_str(), b["forecast"].as_str()) {
                (Some(at), _) => format!("still in port, on demurrage since {at}"),
                (_, Some(at)) => format!("still in port, demurrage will begin {at} if nothing stops"),
                _ => "still in port".into(),
            },
            "rate" => "no result yet: set the cargo quantity and rate, or the allowed time".into(),
            "price" => "no amount yet: set the demurrage and despatch rates".into(),
            "start" => "no result yet: set the notice of readiness or the start".into(),
            "order" => "no amount: a port of the reversible pool starts before the one before it ended".into(),
            "days" => "no result: the time in port is over 400 days".into(),
            _ => "no result: an end is before its start".into(),
        },
    };
    [spent, end].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")
}

/// Id, name and result of a calculation, for the answer of every change.
fn gist(v: &Value) -> (String, Value) {
    let c = &v["calc"];
    let brief = view::with(view::brief(c), json!({ "id": c["id"], "title": v["title"] }));
    let ports: Vec<Value> = list(c, "ports").iter().map(|p| json!({ "id": p["id"], "name": p["name"], "kind": p["kind"], "pool": p["pool"], "problem": v["ports"][text(p, "id")]["problem"] })).collect();
    let pools: Vec<Value> = list(c, "pools").iter().map(|p| json!({ "id": p["id"], "name": p["name"], "way": p["way"] })).collect();
    let said = format!("{} (id {}): {}.", text(v, "title"), c["id"], verdict(&brief));
    (said, json!({ "id": c["id"], "v": c["v"], "title": v["title"], "ports": ports, "pools": pools, "added": v["added"], "demurrage_begins": v["total"]["dem_at"], "undo_steps": v["undo"] }))
}

/// What a change of a calculation answers.
fn answer(did: &str, v: &Value) -> Rpc {
    let (said, result) = gist(v);
    done(format!("{did} {said}"), result)
}

// ---------- tools

fn read(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let v = store::view(&c, &env, store::id_of(args)?)?;
    let k = &v["calc"];
    let (after, mut left) = (text(args, "from"), MOST_ROWS);
    let mut cut = false;
    let mut rows = |all: &[Value]| -> Vec<Value> {
        let all: Vec<&Value> = all.iter().filter(|r| after.is_empty() || text(r, "to") > after).collect();
        cut |= all.len() > left;
        let out: Vec<Value> = all.into_iter().take(left).map(row).collect();
        left -= out.len();
        out
    };
    let sum = |s: &Value| {
        let long = |key: &str| s[key].as_i64().map(time);
        json!({ "allowed": long("allowed"), "used": long("used"), "over": s["left"].as_i64().filter(|l| *l < 0).map(time), "saved": s["left"].as_i64().filter(|l| *l > 0).map(time), "days": s["days"], "kind": s["kind"],
            "amount": s["amount"].as_i64().map(|n| cash(&json!({ "currency": k["currency"], "digits": v["digits"] }), n)), "start": s["start"], "start_by": s["start_by"], "demurrage_begins": s["dem_at"], "still_in_port": s["running"], "counted_until": s["upto"], "demurrage_would_begin": s["forecast"], "problem": s["problem"], "warnings": s["warn"] })
    };
    let only = text(args, "port");
    let mut ports = vec![];
    for p in list(k, "ports") {
        let id = text(p, "id");
        let o = &v["ports"][id];
        let mut p = p.clone();
        if let Some(p) = p.as_object_mut() {
            p.remove("rows");
            p.insert("result".into(), sum(o));
            p.insert("overlaps".into(), o["overlaps"].clone());
            p.insert("outside_time_in_port".into(), o["out"].clone());
            p.insert("estimate".into(), v["estimate"]["ports"][id].clone());
            if only.is_empty() || only == id {
                p.insert("timetable".into(), json!(rows(list(o, "rows"))));
            }
        }
        ports.push(p);
    }
    let pools: Vec<Value> = list(k, "pools").iter().map(|p| view::with(p.clone(), json!({ "result": sum(&v["pools"][text(p, "id")]), "estimate": v["estimate"]["pools"][text(p, "id")] }))).collect();
    let mut out: Map<String, Value> = k.as_object().cloned().unwrap_or_default();
    out.extend([("ports".into(), json!(ports)), ("pools".into(), json!(pools)), ("result".into(), sum(&v["total"])), ("estimate".into(), v["estimate"]["total"].clone()), ("undo_steps".into(), v["undo"].clone()), ("redo_steps".into(), v["redo"].clone())]);
    let money = |key: &str| v["total"][key].as_i64().map(|n| format!("{}{}", if n < 0 { "-" } else { "" }, cash(&json!({ "currency": k["currency"], "digits": v["digits"] }), n.abs())));
    out.extend([("before_cap".into(), json!(money("uncapped"))), ("agreed_less_calculated".into(), json!(money("gap")))]);
    if args["paper"] == true {
        out.insert("paper".into(), view::with(paper::settings(&c)?, json!({ "pictures": paper::has_any(&c)? })));
    }
    let more = if cut { format!(" Only {MOST_ROWS} rows of the timetable are here: ask again with `port` and `from` for the rest.") } else { String::new() };
    done(format!("{}{more}", gist(&v).0), Value::Object(out))
}

fn row(r: &Value) -> Value {
    if !r["mark"].is_null() {
        return json!({ "at": r["at"], "laytime": match text(r, "mark") { "start" => "starts", "stop" => "stops", "again" => "goes on", _ => "ends" } });
    }
    let mut out = json!({ "from": r["from"], "to": r["to"], "pct": r["pct"], "used": time(r["used"].as_i64().unwrap_or(0)) });
    for (key, there) in [("why", r["why"] != ""), ("cause", !r["cause"].is_null()), ("holiday", r["holiday"] != ""), ("records", !list(r, "records").is_empty())] {
        if there {
            out[key] = r[key].clone();
        }
    }
    for (key, name) in [("own", "set_by_hand"), ("late", "on_demurrage"), ("over", "counts_because_on_demurrage")] {
        if r[key] == true {
            out[name] = json!(true);
        }
    }
    if !r["begins"].is_null() {
        out["demurrage_begins"] = r["begins"].clone();
    }
    out
}

fn found(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let mut all = store::find(&c, &env, args)?;
    if args["running"] == true {
        all.retain(|b| b["running"] == true);
    }
    let one = |b: &Value| json!({ "id": b["id"], "title": b["title"], "vessel": b["vessel"], "voyage": b["voyage"], "party": b["party"], "ports": b["ports"], "ended": b["ended"], "result": verdict(b), "in_port": b["stays"], "sample": b["sample"] });
    let rows: Vec<Value> = all.iter().take(MOST_LISTED).map(one).collect();
    let said = match all.len() {
        0 => "No calculation fits. laytime_save makes one with the action `create`.".into(),
        n if n > MOST_LISTED => format!("{n} calculations fit, here are {MOST_LISTED}. Narrow it down with `q`."),
        n => format!("{n} found."),
    };
    done(said, json!({ "rows": rows }))
}

fn results(app: &App, args: &Value) -> Rpc {
    let (from, to) = (text(args, "from"), text(args, "to"));
    let (Some(a), Some(b)) = (day_of(from), day_of(to)) else { return Err(tell("`from` and `to` are days, as YYYY-MM-DD")) };
    if b < a || b - a > 366 {
        return Err(tell("`to` must be 0 to 366 days after `from`"));
    }
    let out = store::results(&app.db()?, &app.env(), from, to)?;
    let n = list(&out, "rows").len();
    done(format!("{n} settled between {from} and {to}{}.", if out["more"] == true { ", and more: ask for fewer days" } else { "" }), out)
}

fn clause_tool(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let change = |method: &str| app.write(|c| app::change(c, &env, method, args));
    match text(args, "action") {
        "read" => {
            let r = clause::read(app, args)?;
            let n = list(&r, "fields").iter().filter(|f| !f["value"].is_null()).count();
            done(format!("{n} conditions found. Nothing is saved yet: show them to the person with their quotes, then call `apply` with the right ones, `v` and the same `text`."), r)
        }
        "apply" => answer("Saved.", &change("clause.apply")?),
        "advise" => {
            let r = clause::advice(app, args)?;
            let rows = list(&r, "rows");
            let sure = rows.iter().filter(|r| !r["pct"].is_null()).count();
            let kept = store::load(&app.db()?, store::id_of(args)?)?.doc;
            done(
                match () {
                    () if rows.is_empty() => "This port has no stoppages or delays.".into(),
                    () if text(&kept, "clause").trim().is_empty() => "There is no clause to go by. Save it first with `apply` and its `text`.".into(),
                    () => format!("The clause settles {sure} of {} rows. `gap` is the change of the result in the smallest unit of the currency, above zero for more demurrage. Nothing is saved yet: `apply_advice` sets the ones the person agrees to.", rows.len()),
                },
                r,
            )
        }
        "apply_advice" => answer("Saved.", &change("advice.apply")?),
        _ => Err(tell("`action` must be one of: read, apply, advise, apply_advice")),
    }
}

fn holidays_tool(app: &App, args: &Value) -> Rpc {
    let id = store::id_of(args)?;
    let at = text(args, "port");
    let v = match text(args, "action") {
        "load" => holidays::load(app, args, holidays::net)?,
        "set" => app.write(|c| {
            let doc = store::load(c, id)?.doc;
            let mut days = port(&doc, at).map(|p| list(p, "holidays").to_vec()).ok_or_else(|| plugin_kit::rpc::user("error.gone"))?;
            let given = list(args, "days");
            days.retain(|d| !list(args, "remove").contains(&d["date"]) && !given.iter().any(|g| g["date"] == d["date"] && !g["name"].is_null()));
            for g in given {
                match days.iter_mut().find(|d| d["date"] == g["date"]) {
                    Some(d) => d["on"] = json!(g["on"] != false),
                    None => days.push(json!({ "date": g["date"], "name": g["name"].as_str().unwrap_or_default(), "on": g["on"] != false, "from": "hand", "part": false })),
                }
            }
            app::change(c, &app.env(), "holidays.set", &json!({ "id": id, "port": at, "days": days }))
        })?,
        _ => return Err(tell("`action` must be load or set")),
    };
    let days = port(&v["calc"], at).map(|p| p["holidays"].clone()).unwrap_or_default();
    let how = match text(&v, "got") {
        "none" => "The holidays could not be loaded, and none were kept. Add them with `set`.",
        "kept" => "The holidays could not be loaded, so earlier ones are used.",
        _ => "Saved.",
    };
    let (said, result) = gist(&v);
    done(format!("{how} {said} Only days with `on` are left out."), view::with(result, json!({ "holidays": days })))
}

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    let out = match name {
        "laytime_list" => found(app, args),
        "laytime_read" => read(app, args),
        "laytime_results" => results(app, args),
        "laytime_term_list" => app.db().and_then(|c| store::terms(&c)).and_then(|rows| done(format!("{} own terms.", rows.len()), json!({ "rows": rows }))),
        "laytime_import_read" => import::read(app, &view::with(args.clone(), json!({ "ai": true, "file": null }))).and_then(|d| {
            let lines: usize = list(&d, "ports").iter().map(|p| list(p, "times").len() + list(p, "records").len()).sum();
            let said = format!("{lines} lines read{}. Nothing is saved yet. Lines with `ok` false need the person: `doubt` says why. Give the right ones and `v` to laytime_import.", if d["by"] == "rules" { " by fixed rules, because the model did not answer" } else { "" });
            done(said, d)
        }),
        "laytime_clause" => clause_tool(app, args),
        "laytime_holidays" => holidays_tool(app, args),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    out.map_err(plain)
}

// ---------- changes

/// Only what was given, by the names the screen uses.
fn renamed(args: &Value, names: &[(&str, &str)]) -> Value {
    names.iter().filter(|(from, _)| !args[*from].is_null()).map(|(from, to)| (to.to_string(), args[*from].clone())).collect::<Map<_, _>>().into()
}

/// Work through one of the methods of the screen.
fn quiet(env: Env, did: &'static str, method: &'static str, args: Value) -> Out<Plan> {
    Ok(Plan::quiet(move |c| app::change(c, &env, method, &args).and_then(|v| answer(did, &v)).map_err(plain)))
}

fn fields(args: &Value) -> Out<&Map<String, Value>> {
    args["fields"].as_object().filter(|f| !f.is_empty()).ok_or_else(|| tell("`fields` is an object of paths and values, with at least one"))
}

/// The screen shows only the pool's rates for a port in a pool, so a rate given for the port goes there.
fn pooled(doc: &Value, set: Vec<Value>) -> Out<(Vec<Value>, bool)> {
    let mut out: Vec<Value> = vec![];
    let mut moved = false;
    for mut one in set {
        if let ["port", id, key @ ("dem" | "des" | "half")] = text(&one, "at").split('/').collect::<Vec<_>>()[..]
            && let Some(pool) = port(doc, id).and_then(|p| p["pool"].as_str())
        {
            one["at"] = json!(format!("pool/{pool}/{key}"));
            moved = true;
        }
        match out.iter().find(|o| o["at"] == one["at"]) {
            Some(o) if o["value"] != one["value"] => return Err(tell(format!("`{}` was given two values: the ports of a pool share its rates", text(&one, "at")))),
            Some(_) => {}
            None => out.push(one),
        }
    }
    Ok((out, moved))
}

pub fn plan(a: &Asked) -> Out<Plan> {
    planned(a).map_err(plain)
}

fn planned(a: &Asked) -> Out<Plan> {
    let (env, args) = (a.app.env(), a.args.clone());
    match (a.tool, a.action) {
        ("laytime_save", "create") => {
            let set = args["fields"].clone();
            quiet(env, "Made.", "create", json!({ "set": if set.is_object() { set } else { json!({}) } }))
        }
        ("laytime_save", "set") => {
            let hour = args["per"] == "hour";
            let priced = |at: &str| ["rate", "dem", "des"].contains(&at.rsplit('/').next().unwrap_or(at)) && !at.contains("/est/") || at == "tiers";
            let set: Vec<Value> = fields(&args)?.iter().map(|(at, v)| if hour && priced(at) { json!({ "at": at, "value": v, "basis": "hour" }) } else { json!({ "at": at, "value": v }) }).collect();
            let doc = store::load(a.db, store::id_of(&args)?)?.doc;
            let (set, moved) = pooled(&doc, set)?;
            quiet(env, if moved { "Saved. Ports settled together share the rates of their pool, so those were changed." } else { "Saved." }, "save", json!({ "id": args["id"], "set": set }))
        }
        ("laytime_save", "copy") => quiet(env, "Copied.", "copy", args),
        ("laytime_save", "add_port") => quiet(env, "Port added.", "port.add", renamed(&args, &[("id", "id"), ("kind", "kind"), ("name", "name"), ("pool", "pool")])),
        ("laytime_save", "move_port") => {
            let mut given = renamed(&args, &[("id", "id"), ("port", "port"), ("pool", "pool")]);
            if given["pool"] == "" {
                given["pool"] = Value::Null;
            } else if given["pool"].is_null() {
                given.as_object_mut().map(|g| g.remove("pool"));
            }
            if let Some(n) = args["position"].as_u64() {
                given["to"] = json!(n.saturating_sub(1));
            }
            quiet(env, "Moved.", "port.move", given)
        }
        ("laytime_save", "pool") => quiet(env, "Saved.", "pool.save", args),
        ("laytime_save", "delete_pool") => quiet(env, "The pool is gone, its ports stay.", "pool.delete", args),
        ("laytime_save", "way") => quiet(env, "Saved.", "way", args),
        ("laytime_records", "add") => {
            let records = list(&args, "records").iter().map(edit::record).collect::<Out<Vec<_>>>()?;
            if records.is_empty() {
                return Err(tell("`records` is empty"));
            }
            let (id, at) = (store::id_of(&args)?, text(&args, "port").to_string());
            Ok(Plan::quiet(move |c| {
                let ids = store::change(c, id, |d| edit::add_records(d, &at, records)).map_err(plain)?;
                let (said, result) = gist(&store::view(c, &env, id)?);
                done(format!("{} records added. {said}", ids.len()), view::with(result, json!({ "record_ids": ids })))
            }))
        }
        ("laytime_records", "change") => {
            let doc = store::load(a.db, store::id_of(&args)?)?.doc;
            let was = port(&doc, text(&args, "port")).and_then(|p| list(p, "records").iter().find(|r| r["id"] == args["record"])).cloned().ok_or_else(|| tell("There is no such record in this port. Read the calculation with laytime_read."))?;
            let given = renamed(&args, &["kind", "from", "to", "pct", "why"].map(|k| (k, k)));
            let mut new = view::with(json!({ "kind": was["kind"], "from": was["from"], "to": was["to"] }), given);
            new = view::with(new, renamed(&args, &[("id", "id"), ("port", "port"), ("record", "record")]));
            quiet(env, "Saved.", "record.save", new)
        }
        ("laytime_records", "delete") => quiet(env, "Deleted.", "record.delete", renamed(&args, &[("id", "id"), ("port", "port"), ("ids", "records")])),
        ("laytime_records", "clean") => quiet(env, "Cleaned up.", "record.clean", args),
        ("laytime_rows", "set") => {
            let given = view::with(renamed(&args, &["id", "port", "from", "to", "pct"].map(|k| (k, k))), json!({ "set": renamed(&args, &[("new_to", "to"), ("new_pct", "pct"), ("why", "why")]) }));
            quiet(env, "Saved.", "row.set", given)
        }
        ("laytime_rows", "split") => quiet(env, "Split.", "row.split", args),
        ("laytime_rows", "merge") => quiet(env, "Joined.", "row.merge", args),
        ("laytime_rows", "reset") => quiet(env, "Back to the term and the records.", "rows.reset", args),
        ("laytime_import", "add") => quiet(env, "Put in.", "import.apply", view::with(args, json!({ "mode": "add" }))),
        ("laytime_import", "replace") => replace(a, env, args),
        ("laytime_terms", "save") => Ok(Plan::quiet(move |c| app::change(c, &env, "term.save", &args).and_then(|r| done(format!("Saved as term {}. Use it with laytime_save as `port/<id>/term` = {{\"term\": {}}}.", r["term"], r["term"]), r.clone())).map_err(plain))),
        ("laytime_terms", "delete") => {
            let ids: Vec<i64> = list(&args, "terms").iter().filter_map(Value::as_i64).collect();
            let named: Vec<Value> = store::terms(a.db)?.into_iter().filter(|t| t["id"].as_i64().is_some_and(|id| ids.contains(&id))).collect();
            if named.is_empty() {
                return Err(tell("None of these terms is there. laytime_term_list shows the ones there are."));
            }
            let names: Vec<&str> = named.iter().map(|t| text(t, "name")).collect();
            let rows = vec![(a.t("card.name", &[]), names.join(", "))];
            let touches = json!(named).to_string();
            Ok(Plan::card(a.t("card.delete_term", &[]), rows, &touches, move |c| {
                let n = store::term_delete(c, &ids).map_err(plain)?;
                done(format!("{n} terms deleted. Calculations keep their copies."), json!({ "deleted": n }))
            }))
        }
        ("laytime_undo", "undo") => quiet(env, "Taken back.", "undo", args),
        ("laytime_undo", "redo") => quiet(env, "Put back.", "redo", args),
        ("laytime_paper", "set") => Ok(Plan::quiet(move |c| {
            paper::set(c, &args["settings"]).map_err(plain)?;
            done("Saved for all statements. The action `make` makes the PDF.", paper::settings(c)?)
        })),
        ("laytime_paper", "make") => {
            let id = store::id_of(&args)?;
            Ok(Plan::quiet(move |c| {
                let made = paper::save(c, &env, id).map_err(plain)?;
                let mut out = done(format!("The statement is ready: {}, {} pages.", text(&made, "name"), made["pages"]), made.clone())?;
                out["files"] = json!([made["file"]]);
                Ok(out)
            }))
        }
        ("laytime_paper", "clear") => {
            let (set, pictures) = (paper::settings(a.db)?, paper::has_any(a.db)?);
            let lines: Vec<&str> = list(&set, "head").iter().filter_map(Value::as_str).filter(|l| !l.is_empty()).collect();
            let rows = vec![(a.t("card.name", &[]), if lines.is_empty() { "-".into() } else { lines.join(", ") }), (a.t("card.count", &[]), (lines.len() + pictures.len()).to_string())];
            let touches = (set.to_string(), pictures);
            Ok(Plan::card(a.t("card.clear_paper", &[]), rows, &touches, move |c| {
                paper::clear(c).map_err(plain)?;
                done("Letterhead, pictures and watermark are deleted.", json!({}))
            }))
        }
        ("laytime_sample", "load") => Ok(Plan::quiet(move |c| {
            let r = app::change(c, &env, "sample.load", &args).map_err(plain)?;
            done(if r["added"] == true { "Three samples put in. laytime_read shows one of them." } else { "The samples are there already." }, r)
        })),
        ("laytime_sample", "clear") => {
            let ids = store::samples(a.db)?;
            if ids.is_empty() {
                return Err(tell("There are no samples."));
            }
            card(a, "card.clear_sample", ids, false)
        }
        ("laytime_delete", "calculation") => {
            let ids: Vec<i64> = list(&args, "ids").iter().filter_map(Value::as_i64).collect();
            if ids.is_empty() {
                return Err(tell("`ids` is empty"));
            }
            card(a, "card.delete", ids, true)
        }
        ("laytime_delete", "port") => {
            let id = store::id_of(&args)?;
            let k = store::load(a.db, id)?;
            let at = text(&args, "port").to_string();
            let p = port(&k.doc, &at).ok_or_else(|| plugin_kit::rpc::user("error.gone"))?;
            let lost = list(p, "records").len() + list(p, "rows").len();
            let rows = vec![(a.t("card.name", &[]), format!("{} · {}", view::shown_title(&env, &k.doc), text(p, "name"))), (a.t("card.lost", &[]), lost.to_string())];
            let touches = (id, at.clone(), p.to_string());
            Ok(Plan::card(a.t("card.delete_port", &[]), rows, &touches, move |c| app::change(c, &env, "port.delete", &json!({ "id": id, "port": at })).and_then(|v| answer("Port deleted. laytime_undo brings it back.", &v)).map_err(plain)))
        }
        _ => Err(tell(format!("unknown action: {}", a.action))),
    }
}

/// The card of a deletion: every name, the ports and the amounts.
fn card(a: &Asked, title: &str, ids: Vec<i64>, named: bool) -> Out<Plan> {
    let env = a.app.env();
    let all: Vec<store::Calc> = ids.iter().map(|id| store::load(a.db, *id)).collect::<Out<_>>()?;
    let briefs: Vec<Value> = all.iter().map(|k| view::brief(&k.doc)).collect();
    let mut rows = vec![(a.t("card.count", &[]), all.len().to_string())];
    for (k, b) in all.iter().zip(&briefs).take(10) {
        rows.push((a.t("card.name", &[]), view::shown_title(&env, &k.doc)));
        if named {
            rows.push((a.t("card.ports", &[]), list(b, "ports").len().to_string()));
            rows.push((a.t("card.amount", &[]), amount(a, b)));
        }
    }
    let touches: Vec<(i64, i64)> = all.iter().map(|k| (k.id, k.v)).collect();
    Ok(Plan::card(a.t(title, &[]), rows, &touches, move |c: &Connection| {
        let n = store::delete(c, &ids).map_err(plain)?;
        done(format!("{n} calculations deleted."), json!({ "deleted": n }))
    }))
}

/// The amount on a card, in the person's language.
fn amount(a: &Asked, b: &Value) -> String {
    let side = match text(b, "kind") {
        "demurrage" => "sum.dem",
        "despatch" => "sum.des",
        _ => return "-".into(),
    };
    b["amount"].as_i64().map_or("-".into(), |n| format!("{} {}", a.t(side, &[]), cash(b, n)))
}

fn replace(a: &Asked, env: Env, args: Value) -> Out<Plan> {
    let k = store::load(a.db, store::id_of(&args)?)?;
    if args["v"] != k.v {
        return Err(plugin_kit::rpc::user("error.stale"));
    }
    let mut after = k.doc.clone();
    let (_, lost) = import::put(&mut after, "replace", list(&args, "parts"))?;
    let added: usize = list(&args, "parts").iter().map(|p| list(p, "records").len()).sum();
    let rows = vec![
        (a.t("card.name", &[]), view::shown_title(&env, &k.doc)),
        (a.t("card.lost", &[]), lost.to_string()),
        (a.t("card.added", &[]), added.to_string()),
        (a.t("card.before", &[]), amount(a, &view::brief(&k.doc))),
        (a.t("card.after", &[]), amount(a, &view::brief(&after))),
    ];
    let touches = (k.id, k.v, args["parts"].to_string());
    let given = view::with(args, json!({ "mode": "replace" }));
    Ok(Plan::card(a.t("card.replace", &[]), rows, &touches, move |c| app::change(c, &env, "import.apply", &given).and_then(|v| answer("Replaced. laytime_undo brings the old records back.", &v)).map_err(plain)))
}
