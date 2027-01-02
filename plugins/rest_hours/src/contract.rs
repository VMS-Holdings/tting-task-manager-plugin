//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools` and `plans`.
use crate::rpc::{Fault, Out, USER_ERROR, s};
use crate::time::WEEKDAYS;
use crate::view::{self, ACTIVITIES};
use serde_json::{Map, Value, json};

pub const CREW: &str = "rest_hours_crew";
pub const NOW: &str = "rest_hours_now";
pub const DAYS: &str = "rest_hours_days";
pub const VIOLATIONS: &str = "rest_hours_violations";
pub const TRY: &str = "rest_hours_try";
pub const RECORD: &str = "rest_hours_record";
pub const EDIT_CREW: &str = "rest_hours_edit_crew";
pub const EDIT_ASSIGNMENT: &str = "rest_hours_edit_assignment";
pub const EDIT_DAY: &str = "rest_hours_edit_day";
pub const EDIT_SCHEDULE: &str = "rest_hours_edit_schedule";
pub const EDIT_RULE: &str = "rest_hours_edit_rule";
pub const EDIT_SHIP: &str = "rest_hours_edit_ship";
pub const SAMPLE: &str = "rest_hours_sample";

/// Days one call may change.
pub const MOST: usize = 200;

/// A tool that changes no record.
struct Read {
    name: &'static str,
    does: &'static str,
    props: fn() -> Value,
    need: &'static [&'static str],
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// Makes files.
    makes: bool,
}

/// A tool that changes one kind of record, one of `acts` at a time.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    /// The schema of every argument its actions take, by name.
    props: fn() -> Value,
    acts: &'static [Act],
}

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do, as its card does.
    foretells: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], foretells: &[] };

const READS: &[Read] = &[
    Read {
        name: CREW,
        does: "Seafarers with rank, time on board and rule, the ship, and the rules for hours of rest. Find people by name or rank with `query`. With `id`: the assignments, the weekly schedule and the counts of records of one person. `shown_together` are the people the screen shows side by side.",
        props: || json!({ "query": { "type": "string" }, "id": { "type": "integer" } }),
        need: &[],
        covers: &["boot", "crew", "rules", "schedule"],
        makes: false,
    },
    Read {
        name: NOW,
        does: "Everybody on board now: working or resting, breaking a rule or not, until when each may work or has to rest, and the hours of work and rest in the last 24 hours and 7 days. The hours in `last_7_days` are null when the person's rule has no limit for 7 days.",
        props: || json!({}),
        need: &[],
        covers: &["now", "recent"],
        makes: false,
    },
    Read {
        name: DAYS,
        does: "Work, rest, notes and violations by day, for up to 15 people and 31 days. `reason` is there only while the day breaks a rule.",
        props: || json!({ "crew": ids("1 to 15 ids."), "from": date(""), "to": date("Default `from`.") }),
        need: &["crew", "from"],
        covers: &["sheet", "team", "record", "recent"],
        makes: false,
    },
    Read {
        name: VIOLATIONS,
        does: "Violations of a period of up to a year: counts for each person, each day with what was broken and its reason, and the days whose reason is missing.",
        props: || json!({ "from": date(""), "to": date(""), "crew": ids("Default everybody."), "ranks": { "type": "array", "items": { "type": "string" }, "description": "Ranks as rest_hours_crew gives them. Default all." } }),
        need: &["from", "to"],
        covers: &["violations"],
        makes: false,
    },
    Read {
        name: TRY,
        does: "Tries without saving. `days`: which violations other hours would bring in the seven days after. `job`: who can do a job without breaking a rule, the least worked first, and why the others cannot. With both, the job is planned on top of the changed days. `safe`: which hours a person has to rest today or on a later day so that the day breaks no rule, and who could work them instead.",
        props: try_props,
        need: &[],
        covers: &["try", "try.find", "try.safe", "log.preview"],
        makes: false,
    },
    Read {
        name: RECORD,
        does: "Makes a file for the user: `month` is the monthly record of one person (html to print, or csv), `violations` a csv list of a period, with `text` as an explanation at its end.",
        props: || {
            json!({ "kind": { "type": "string", "enum": ["month", "violations"] }, "crew_id": { "type": "integer" }, "month": { "type": "string", "description": "YYYY-MM" }, "format": { "type": "string", "enum": ["html", "csv"] },
                "from": date(""), "to": date(""), "crew": ids("Default everybody."), "text": { "type": "string" } })
        },
        need: &["kind"],
        covers: &["record.save", "violations.save"],
        makes: true,
    },
];

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_CREW,
        does: "Changes the seafarers.",
        props: person_props,
        acts: &[
            Act { name: "add_crew", does: "Adds a seafarer, with an assignment when `rank` and `start` are given.", needs: &["name"], may: &["dept", "rank", "start", "end", "watch", "may_vary", "note"], covers: &["crew.save"], ..ACT },
            Act { name: "update_crew", does: "Changes a name or department.", needs: &["crew_id"], may: &["name", "dept"], covers: &["crew.save"], ..ACT },
            Act { name: "show_together", does: "Chooses who the screen shows side by side, in place of those before. An empty list shows nobody.", needs: &["crew"], covers: &["team.pick"], ..ACT },
            Act { name: "delete_crew", does: "Removes a seafarer and all records, for good.", needs: &["crew_id"], asks: true, covers: &["crew.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_ASSIGNMENT,
        does: "Changes the assignments: the times a seafarer is on board, with the rank.",
        props: person_props,
        acts: &[
            Act { name: "add_assignment", does: "Adds a time on board. Two of one person cannot overlap.", needs: &["crew_id", "rank", "start"], may: &["end", "watch", "may_vary", "note"], covers: &["assignment.save"], ..ACT },
            Act { name: "update_assignment", does: "Changes an assignment. Refused when days, notes or reasons would fall outside: use `shorten_assignment` then.", needs: &["assignment_id"], may: &["rank", "start", "end", "watch", "may_vary", "note"], covers: &["assignment.save"], ..ACT },
            Act { name: "shorten_assignment", does: "Changes the dates of an assignment and removes what was written on the days it loses, for good.", needs: &["assignment_id"], may: &["start", "end"], asks: true, covers: &["assignment.save"], ..ACT },
            Act { name: "delete_assignment", does: "Removes an assignment and all that was written on its days, for good.", needs: &["assignment_id"], asks: true, covers: &["assignment.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_DAY,
        does: "Changes what is written down for a day: the hours, the note, and why it broke a rule. Changing hours answers with the violations there are afterwards and a `batch` for `undo`.",
        props: day_props,
        acts: &[
            Act { name: "set_days", does: "Writes the work of up to 200 days: `mode` replace (default) or add. What runs past midnight is added to the next day. Can be undone.", needs: &["days"], may: &["mode"], covers: &["days.save", "days.fill", "log.save"], ..ACT },
            Act { name: "revert_days", does: "Puts days back to the schedule. Can be undone.", needs: &["crew_id", "dates"], covers: &["days.revert"], ..ACT },
            Act { name: "clear_days", does: "Makes days all rest. Can be undone.", needs: &["crew_id", "dates"], covers: &["days.clear"], ..ACT },
            Act { name: "undo", does: "Takes back one change of days by the `batch` its answer gave, unless a day changed since.", needs: &["batch"], covers: &["undo"], ..ACT },
            Act { name: "start_work", does: "Begins the clock of a person who starts working now.", needs: &["crew_id"], covers: &["clock.start"], ..ACT },
            Act { name: "stop_work", does: "Ends the work of now and writes it down. `at` when it ended earlier.", needs: &["crew_id"], may: &["at"], covers: &["clock.stop"], ..ACT },
            Act { name: "drop_clock", does: "Throws a running clock away without writing work down.", needs: &["crew_id"], asks: true, covers: &["clock.drop"], ..ACT },
            Act { name: "set_note", does: "Writes the note of a day. Empty text removes it.", needs: &["crew_id", "date", "text"], covers: &["note.save", "log.save"], ..ACT },
            Act { name: "set_cause", does: "Writes why a day broke a rule and what was done about it.", needs: &["crew_id", "date", "activity", "measure"], may: &["remark"], covers: &["cause.save", "causes.save"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_SCHEDULE,
        does: "Changes the weekly schedule of a seafarer.",
        props: || {
            let week: Map<String, Value> = WEEKDAYS.iter().map(|d| (d.to_string(), hours("Work of this weekday."))).collect();
            json!({ "crew_id": crew_id(), "week": { "type": "object", "additionalProperties": false, "properties": week }, "from": date("Default today."), "watch": watch(), "may_vary": may_vary() })
        },
        acts: &[Act { name: "set_schedule", does: "Changes the weekly schedule from a day on (default today). Weekdays left out stay. Refused when it breaks a rule. Days written by hand stay.", needs: &["crew_id", "week"], may: &["from", "watch", "may_vary"], asks: true, covers: &["schedule.save"], foretells: &["schedule.check"] }],
    },
    Edit {
        name: EDIT_RULE,
        does: "Changes the rules for hours of rest and who goes by which.",
        props: || json!({ "rule_id": { "type": ["integer", "null"], "description": "From rest_hours_crew." }, "rule": rule_props(), "rank": rank(), "from": date("Default today.") }),
        acts: &[
            Act { name: "save_rule", does: "Makes a new rule of the user's own.", needs: &["rule"], covers: &["rule.save"], ..ACT },
            Act { name: "change_rule", does: "Changes numbers of a rule of the user's own, or the switches `opa`, `ex_day`, `ex_week` of any. All days under it are checked anew.", needs: &["rule_id", "rule"], asks: true, covers: &["rule.save"], foretells: &["rule.check"], ..ACT },
            Act { name: "apply_rule", does: "Gives the ship, or one `rank`, another rule from a day on (default today). A rank without `rule_id` goes back to the ship's rule.", may: &["rule_id", "rank", "from"], asks: true, covers: &["rule.apply"], ..ACT },
            Act { name: "delete_rule", does: "Removes a rule of the user's own that nothing uses.", needs: &["rule_id"], asks: true, covers: &["rule.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_SHIP,
        does: "Changes the ship.",
        props: || json!({ "name": text("Of the ship."), "imo": text("7 digits."), "flag": text("Flag state.") }),
        acts: &[Act { name: "set_ship", does: "Writes what the records say about the ship. What is left out stays.", may: &["name", "imo", "flag"], covers: &["ship.save"], ..ACT }],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up crew to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load_sample", does: "Adds a made-up crew of seven to look around.", covers: &["sample.load"], ..ACT },
            Act { name: "clear_sample", does: "Removes the made-up crew and all that was written for it.", asks: true, covers: &["sample.clear"], ..ACT },
        ],
    },
];

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every three seconds to see whether something changed."),
    ("try.read", "Has a model read a sentence about a job to fill in the form. The assistant reads the sentence itself and asks rest_hours_try."),
    ("log.read", "Has a model read pasted text into rows for the person to look over. The assistant reads the text itself, tries it with rest_hours_try and writes it with rest_hours_edit_day."),
    ("causes.fill", "Has a model suggest reasons from the notes of the days. The assistant reads the same notes with rest_hours_days and writes a reason with rest_hours_edit_day."),
    ("explain", "Has a model write a paragraph about the violations of a period. The assistant has the same numbers from rest_hours_violations and writes it itself."),
];

/// One table of the storage. `why` says why no tool reads it.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: &[Table] = &[
    Table { name: "settings", reads: &[CREW], changes: &[EDIT_SHIP, EDIT_CREW, SAMPLE], why: "" },
    Table { name: "crew", reads: &[CREW], changes: &[EDIT_CREW, SAMPLE], why: "" },
    Table { name: "assignments", reads: &[CREW], changes: &[EDIT_ASSIGNMENT, EDIT_CREW, EDIT_SCHEDULE, SAMPLE], why: "" },
    Table { name: "schedules", reads: &[CREW], changes: &[EDIT_SCHEDULE, EDIT_ASSIGNMENT, EDIT_CREW, SAMPLE], why: "" },
    Table { name: "days", reads: &[DAYS, NOW, VIOLATIONS], changes: &[EDIT_DAY, EDIT_ASSIGNMENT, EDIT_CREW, SAMPLE], why: "" },
    Table { name: "notes", reads: &[DAYS, VIOLATIONS], changes: &[EDIT_DAY, EDIT_ASSIGNMENT, EDIT_CREW, SAMPLE], why: "" },
    Table { name: "causes", reads: &[DAYS, VIOLATIONS], changes: &[EDIT_DAY, EDIT_ASSIGNMENT, EDIT_CREW, SAMPLE], why: "" },
    Table { name: "rules", reads: &[CREW], changes: &[EDIT_RULE], why: "" },
    Table { name: "rule_use", reads: &[CREW], changes: &[EDIT_RULE], why: "" },
    Table { name: "clocks", reads: &[NOW], changes: &[EDIT_DAY, EDIT_CREW, SAMPLE], why: "" },
    Table { name: "changes", reads: &[], changes: &[EDIT_DAY, EDIT_CREW, SAMPLE], why: "What the days held before the last changes, kept for undo. The answer to a change gives the `batch` that takes it back." },
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- schemas ----------

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn date(about: &str) -> Value {
    json!({ "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": about })
}

fn hours(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string", "pattern": "^\\d{2}:\\d{2}-\\d{2}:\\d{2}$" }, "description": about })
}

fn ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "description": about })
}

fn dept() -> Value {
    json!({ "type": "string", "enum": ["deck", "engine", "catering", "other"] })
}

fn crew_id() -> Value {
    json!({ "type": "integer", "description": "From rest_hours_crew." })
}

fn rank() -> Value {
    text("An id such as #chief_officer, listed by rest_hours_crew, or any other rank as text.")
}

fn watch() -> Value {
    json!({ "type": "boolean", "description": "Keeps a watch." })
}

fn may_vary() -> Value {
    json!({ "type": "boolean", "description": "Hours may vary." })
}

/// The hours of one person on one day.
fn change() -> Value {
    let work = hours("Work as [\"08:00-12:00\", \"22:00-02:00\"], in quarter hours. An end not after its start is on the next day. Empty: all rest.");
    schema(json!({ "crew_id": { "type": "integer" }, "date": date("The day the work begins."), "work": work }), &["crew_id", "date", "work"])
}

fn person_props() -> Value {
    json!({
        "crew_id": crew_id(), "assignment_id": { "type": "integer", "description": "From rest_hours_crew with `id`." }, "name": text("Of the seafarer."), "dept": dept(), "rank": rank(), "start": date("First day on board."),
        "end": { "type": ["string", "null"], "description": "Last day on board, YYYY-MM-DD. null: open." }, "watch": watch(), "may_vary": may_vary(), "note": text("On the assignment."),
        "crew": { "type": "array", "maxItems": view::TOGETHER, "items": { "type": "integer" }, "description": "Up to 15 ids." },
    })
}

fn day_props() -> Value {
    let activity: Vec<&str> = ACTIVITIES.iter().map(|a| a.0).collect();
    let measures: Vec<String> = ACTIVITIES.iter().map(|(id, _)| format!("{id}: {}", view::actions(id).join(" "))).collect();
    json!({
        "crew_id": crew_id(), "days": { "type": "array", "minItems": 1, "maxItems": MOST, "items": change() }, "mode": { "type": "string", "enum": ["replace", "add"] },
        "dates": { "type": "array", "minItems": 1, "maxItems": MOST, "items": date("") }, "batch": text("From the answer to a change of days."), "at": text("YYYY-MM-DD HH:MM"), "date": date(""), "text": text("At most 200 letters."),
        "activity": { "type": "string", "enum": activity }, "measure": text(&format!("What was done. By activity: {}.", measures.join("; "))), "remark": text("At most 200 letters."),
    })
}

fn rule_props() -> Value {
    let limit = |about: &str| json!({ "type": ["number", "null"], "description": about });
    let on = |about: &str| json!({ "type": "boolean", "description": about });
    json!({ "type": "object", "additionalProperties": false, "description": "Hours in steps of 0.25. null: no such limit.", "properties": {
        "name": { "type": "string" }, "about": { "type": "string" }, "basis": { "type": "string", "enum": ["rest", "work"], "description": "Whether `day` and `week` are the least rest or the most work." },
        "continuous": limit("Least unbroken rest in any 24 hours."), "day": limit("In any 24 hours."), "week": limit("In any 7 days."),
        "split": limit("Least rest in the two longest pieces of any 24 hours. Only for `basis` work: with rest it is the same as `day`."),
        "opa": on("Also check OPA 90: at most 15 hours of work in 24 and 36 in 72."), "opa_day": { "type": "number", "description": "Other hours in 24 for `opa`." }, "opa_three": { "type": "number", "description": "Other hours in 72 for `opa`." },
        "ex_day": on("Allow the daily exception. Only for STCW."), "ex_week": on("Allow the weekly exception. Only for STCW.") } })
}

fn try_props() -> Value {
    let job = json!({ "date": date(""), "time": text("20:00-22:00"), "people": { "type": "integer", "minimum": 1, "maximum": 50 }, "dept": dept(), "crew": ids("People the user named for the job. They go first, and nobody takes the place of one who cannot.") });
    json!({ "days": { "type": "array", "maxItems": 60, "items": change() }, "job": schema(job, &["date", "time"]), "safe": schema(json!({ "crew_id": crew_id(), "date": date("Today or later.") }), &["crew_id", "date"]) })
}

// ---------- what the app is told ----------

impl Read {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "inputSchema": schema((self.props)(), self.need), "annotations": { "readOnlyHint": !self.makes }, "covers": self.covers })
    }
}

impl Act {
    fn line(&self) -> String {
        let named = |says: &str, all: &[&str]| if all.is_empty() { String::new() } else { format!(" {says} `{}`.", all.join("`, `")) };
        format!("- `{}`: {}{}{}{}", self.name, self.does, named("Needs", self.needs), named("May have", self.may), if self.asks { " The user approves it on a card." } else { "" })
    }
}

impl Edit {
    /// None: every action needs a card, and outside the app there is none.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut covers: Vec<&str> = acts.iter().flat_map(|a| a.covers.iter().chain(a.foretells)).copied().collect();
        covers.sort_unstable();
        covers.dedup();
        let lines: Vec<String> = acts.iter().map(|a| a.line()).collect();
        let mut edit = json!({ "name": self.name, "description": format!("{}\n{}", self.does, lines.join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
        if !asking.is_empty() {
            edit["ask"] = json!(asking);
        }
        Some(edit)
    }

    /// The action asked for, with everything it needs and nothing it does not take.
    pub fn act(&self, args: &Value, outside: bool) -> Out<&'static Act> {
        let name = s(args, "action");
        let Some(act) = self.acts.iter().find(|a| a.name == name) else {
            return Err(tell(format!("`action` of {} must be one of: {}", self.name, self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))));
        };
        if outside && act.asks {
            return Err(tell(format!("`{name}` works only in a conversation inside the app, where the user can approve it")));
        }
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), text(""))]);
        for k in act.needs.iter().chain(act.may) {
            props.insert(k.to_string(), all[*k].clone());
        }
        fits(&schema(Value::Object(props), act.needs), args, "", &format!("`{name}` of {}", self.name))?;
        Ok(act)
    }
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
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

/// Some assistants send every argument there is, with null for those they do not mean. It stays only where the schema gives it a meaning.
fn meant(of: &Value, v: &Value) -> Value {
    let gives = |of: &Value| of["type"].as_array().is_some_and(|t| t.iter().any(|t| t == "null"));
    match v {
        Value::Object(o) => o.iter().map(|(k, v)| (k, &of["properties"][k], v)).filter(|(_, p, v)| !v.is_null() || gives(p)).map(|(k, p, v)| (k.clone(), meant(p, v))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(|v| meant(&of["items"], v)).collect(),
        other => other.clone(),
    }
}

pub fn meant_for(name: &str, args: &Value) -> Value {
    let tool = list(false).into_iter().find(|t| t["name"] == name).unwrap_or_default();
    meant(&tool["inputSchema"], args)
}

/// Refuses what a reading tool does not take.
pub fn may_read(name: &str, args: &Value) -> Out<()> {
    let tool = READS.iter().find(|r| r.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    fits(&schema((tool.props)(), tool.need), args, "", name)?;
    // What the other kind of file goes by would be left aside without a word.
    let aside: &[&str] = match (name, args["kind"].as_str()) {
        (RECORD, Some("month")) => &["from", "to", "crew", "text"],
        (RECORD, Some("violations")) => &["crew_id", "month", "format"],
        (CREW, _) if !args["id"].is_null() => &["query"],
        _ => &[],
    };
    match aside.iter().find(|k| !args[**k].is_null() && args[**k] != "" && args[**k] != json!([])) {
        Some(k) if name == CREW => Err(tell(format!("{name} takes no `{k}` together with `id`. Nothing was done."))),
        Some(k) => Err(tell(format!("{name} takes no `{k}` for `kind` {}. Nothing was done.", s(args, "kind")))),
        None => Ok(()),
    }
}

/// Refuses what the schema does not take: an argument nobody reads would look as if it had been followed.
/// `at` is where `v` stands in the call, and empty for the call itself.
fn fits(of: &Value, v: &Value, at: &str, call: &str) -> Out<()> {
    let here = if at.is_empty() { call.to_string() } else { format!("`{at}`") };
    let no = |why: String| Err(tell(format!("{here} {why}. Nothing was done.")));
    if v.is_null() {
        return Ok(());
    }
    let is = |kind: &str| match kind {
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    };
    let kinds: Vec<&str> = of["type"].as_str().into_iter().chain(of["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(k)) {
        return no(format!("must be of type {}", kinds.join(" or ")));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        return no(format!("must be one of: {}", all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
    }
    if let Some(n) = v.as_i64().filter(|n| of["minimum"].as_i64().is_some_and(|m| *n < m) || of["maximum"].as_i64().is_some_and(|m| *n > m)) {
        return no(format!("is {n} and must be {} to {}", of["minimum"], of["maximum"]));
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (of["minItems"].as_u64().unwrap_or(0) as usize, of["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
        if !(least..=most).contains(&list.len()) {
            return no(format!("must hold {least} to {most}"));
        }
        for (n, one) in list.iter().enumerate() {
            if one.is_null() {
                return no(format!("holds null at {n}"));
            }
            fits(&of["items"], one, &format!("{at}[{n}]"), call)?;
        }
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    for (k, one) in given {
        match of["properties"].get(k) {
            Some(p) => fits(p, one, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, call)?,
            None if one.is_null() => {}
            None => return no(format!("takes no `{k}`")),
        }
    }
    match of["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v[*k].is_null()) {
        Some(k) => no(format!("needs `{k}`")),
        None => Ok(()),
    }
}
