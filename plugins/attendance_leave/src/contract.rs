//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools`.
use crate::form::given;
use crate::rpc::{Fault, Out, USER_ERROR, s};
use serde_json::{Map, Value, json};

pub const MONTH: &str = "attendance_leave_month";
pub const RECORDS: &str = "attendance_leave_records";
pub const BALANCE: &str = "attendance_leave_balance";
pub const ACCRUAL: &str = "attendance_leave_accrual";
pub const REQUESTS: &str = "attendance_leave_requests";
pub const SETUP: &str = "attendance_leave_setup";
pub const TIDY: &str = "attendance_leave_tidy";
pub const FROM_HR: &str = "attendance_leave_from_hr";
pub const MONTH_WORK: &str = "attendance_leave_month_work";
pub const EDIT_RECORDS: &str = "attendance_leave_edit_records";
pub const EDIT_LEAVE: &str = "attendance_leave_edit_leave";
pub const EDIT_ADJUSTMENTS: &str = "attendance_leave_edit_adjustments";
pub const EDIT_STAFF: &str = "attendance_leave_edit_staff";
pub const EDIT_HOLIDAYS: &str = "attendance_leave_edit_holidays";
pub const EDIT_ISSUES: &str = "attendance_leave_edit_issues";
pub const SETTINGS: &str = "attendance_leave_settings";
pub const SAMPLE: &str = "attendance_leave_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [MONTH_WORK];

const MOST: usize = 100;

/// A tool that changes nothing the person wrote.
struct Read {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    props: fn() -> Value,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// Has the model make something that stays on the screen. Only in the app.
    makes: bool,
}

/// A tool that changes one kind of thing, one of `acts` at a time.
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
    /// The methods of the screen it does the work of. Where it asks, the screen asks as well.
    covers: &'static [&'static str],
    /// Covered too, but the screen does not ask: the person sees the value they write over there.
    seen: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], seen: &[] };

const READS: &[Read] = &[
    Read {
        name: MONTH,
        does: "One month of attendance: for each person the workdays, days they came, hours worked and overtime, times late and left early, days absent, missing times and days of leave. Also `issues`, what is still to look into, each with an `id`; requests that wait and annual leave that is short are of all months. `judged_until`: absences are only told up to this day.",
        needs: &[],
        props: || json!({ "month": month(), "staff": who("Name or id of a person. Default: everyone.") }),
        covers: &["state"],
        makes: false,
    },
    Read {
        name: RECORDS,
        does: "Each day of one person: `state` (done, working, no_in and no_out: a time is missing, absent, leave, leave_work: came while on leave, off, off_work: came on a day off, out: not at the company, blank: nothing known), the planned and real times, hours worked, overtime, minutes late and early, notes.",
        needs: &["staff", "from", "to"],
        props: || json!({ "staff": who("Name or id of a person."), "from": text("YYYY-MM-DD"), "to": text("YYYY-MM-DD, at most 92 days in all.") }),
        covers: &["state"],
        makes: false,
    },
    Read {
        name: BALANCE,
        does: "Annual leave as it stands on a day: granted, used, waiting (`pending`), `left`, `free` (left without what waits), `short`, the grants with the last day of each, and the corrections. Worked out by the Korean Labor Standards Act; attendance under 80% is not taken into account.",
        needs: &[],
        props: || json!({ "staff": who("Name or id of a person. Default: everyone."), "as_of": text("YYYY-MM-DD. Default: today.") }),
        covers: &["state"],
        makes: false,
    },
    Read {
        name: ACCRUAL,
        does: "How many days of annual leave someone who joined on a day has on another day, by the Korean Labor Standards Act. Nothing is kept.",
        needs: &["joined"],
        props: || json!({ "joined": text("YYYY-MM-DD"), "as_of": text("YYYY-MM-DD. Default: today."), "basis": one(&["joined", "fiscal"], "Default: the one set in the plugin."), "round": one(&["exact", "half"], "Only for `fiscal`. Default: the one set in the plugin.") }),
        covers: &["staff.peek"],
        makes: false,
    },
    Read {
        name: REQUESTS,
        does: "Requests for leave with their `id`, days, reason and state. Those that wait come first, then the latest. At most 300 at once: `total` is how many there are, `more` how many are left out.",
        needs: &[],
        props: || json!({ "staff": who("Name or id of a person. Default: everyone."), "state": one(&["pending", "approved", "rejected", "cancelled"], "Only these."), "from": text("Only leave on or after this day, YYYY-MM-DD."), "to": text("Only leave on or before this day, YYYY-MM-DD.") }),
        covers: &["state"],
        makes: false,
    },
    Read {
        name: SETUP,
        does: "The staff with their first day, workdays and hours, the days off, the rules, and whether the made-up sample is in (`sample`).",
        needs: &[],
        props: || json!({}),
        covers: &["state"],
        makes: false,
    },
    Read {
        name: FROM_HR,
        does: "Where the staff here differ from the employees of the HR records plugin: `new` is not here yet, `change` has another first or last day, `who` has the same name as the people in `options` and only the user knows which of them it is, or that it is someone new. Empty when nothing differs or that plugin is not there. `read_on`: it did not answer now, this is from that day. `note`: why it cannot be read at all.",
        needs: &[],
        props: || json!({}),
        covers: &["hr.read"],
        makes: false,
    },
    Read {
        name: MONTH_WORK,
        does: "What one calendar month came to for each person, always without the made-up sample: what another plugin works out pay from. `worked` and the `minutes` of `overtime` and `day_off_work` are minutes, day by day; `leave`, `other_leave`, `absent`, `nights`, `leave_worked` and `missing` are days. `leave_worked` and `missing` days are in neither list. `from` is who the person is in the HR records plugin, and `until` the last day with a record. Never turn it into pay. For how the month went, lateness or what is still to look into, use attendance_leave_month.",
        needs: &["month"],
        props: || json!({ "month": text("YYYY-MM.") }),
        covers: &[],
        makes: false,
    },
    Read {
        name: TIDY,
        does: "Has the plugin's AI sum up a month: a short summary, what to look into first, and a message to ask each person about what is open. Nothing is sent. It is kept on the plugin's screen. It takes up to 3 minutes.",
        needs: &[],
        props: || json!({ "month": month() }),
        covers: &["review"],
        makes: true,
    },
];

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_RECORDS,
        does: "Changes when people came and left.",
        props: || {
            let time = |about: &str| json!({ "type": ["string", "null"], "description": about });
            let record = json!({
                "staff": who("Name or id of a person."), "day": text("YYYY-MM-DD, the day the work began."), "came": time("HH:MM. With replace_records null removes it."), "went": time("HH:MM. Earlier than `came`: on the next day. With replace_records null removes it."),
                "next": flag("`went` is on the next day. Leave it out to have that worked out; false refuses a `went` earlier than `came`."),
                "rest": { "type": ["integer", "null"], "minimum": 0, "description": "Minutes of rest, only when they are known. Otherwise worked out. With replace_records null has it worked out again." },
                "note": time("At most 200 characters. With replace_records null or an empty text removes it."),
            });
            json!({ "records": many(record, &["staff", "day"], "One for each person and day."), "staff": who("Name or id of a person."), "day": text("YYYY-MM-DD.") })
        },
        acts: &[
            Act { name: "put_records", does: "Writes when people came and left. Only empty fields are filled: a day that already has another value is left as it is and named in `conflicts`.", needs: &["records"], covers: &["record.save"], ..ACT },
            Act { name: "replace_records", does: "Writes over what a day already has, only when the user wants the kept value changed. Fields that are left out stay.", needs: &["records"], asks: true, seen: &["record.save"], ..ACT },
            Act { name: "delete_record", does: "Removes the record of one person and day.", needs: &["staff", "day"], asks: true, covers: &["record.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_LEAVE,
        does: "Changes the requests for leave.",
        props: || {
            json!({
                "id": { "type": "integer", "description": "Of a request from attendance_leave_requests." }, "staff": who("Name or id of a person."),
                "kind": one(&["annual", "am", "pm", "other"], "`annual` takes 1 day of annual leave for each workday, `am` (morning off) and `pm` (afternoon off) 0.5, `other` none."),
                "label": text("Only for `other`: the name of the leave, such as sick leave. At most 40 characters."), "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD. Default: the same day. Not for `am` and `pm`."),
                "reason": text("At most 200 characters. With change_leave an empty text removes it."),
                "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of requests, from attendance_leave_requests." },
                "decision": { "type": "string", "enum": ["approved", "rejected", "cancelled"] }, "why": text("Only for `rejected`: why. At most 200 characters."),
            })
        },
        acts: &[
            Act { name: "request_leave", does: "Asks for leave. It waits for approval. Returns the days left before and after.", needs: &["staff", "kind", "from"], may: &["to", "label", "reason"], covers: &["leave.save", "leave.check"], ..ACT },
            Act { name: "change_leave", does: "Changes the given fields of a request that still waits. With `from` and no `to` it keeps its length.", needs: &["id"], may: &["staff", "kind", "from", "to", "label", "reason"], covers: &["leave.save"], ..ACT },
            Act {
                name: "decide_leave",
                does: "Approves, rejects or cancels 1 to 100 leaves, one by one by day. What cannot be done is left and named in `failed`. Only waiting ones can be approved or rejected; an approved one can be cancelled.",
                needs: &["ids", "decision"],
                may: &["why"],
                asks: true,
                covers: &["leave.decide", "leave.approve"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_ADJUSTMENTS,
        does: "Changes the corrections of someone's annual leave.",
        props: || {
            json!({
                "id": { "type": "integer", "description": "Of a correction, from attendance_leave_balance." }, "staff": who("Name or id of a person."), "sign": one(&["add", "used"], "Gives days, or counts them as used."),
                "days": { "type": "number", "description": "0.01 to 365, at most two decimals." }, "day": text("YYYY-MM-DD. The day it counts from or was used, default today."),
                "until": text("Only for `add`: last day the days can be used on. Default: a year."), "note": text("At most 200 characters."),
            })
        },
        acts: &[
            Act { name: "adjust", does: "Corrects someone's annual leave: `add` gives days, `used` counts days as used before this plugin.", needs: &["staff", "sign", "days"], may: &["day", "until", "note"], covers: &["adjust.save"], ..ACT },
            Act { name: "delete_adjustment", does: "Removes one correction.", needs: &["id"], asks: true, covers: &["adjust.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_STAFF,
        does: "Changes the staff.",
        props: || {
            let person = json!({
                "id": text("`id` of a person from attendance_leave_from_hr."), "staff": { "type": ["integer", "string"], "description": "`staff` of the row or of the option the user says it is, or `new` for someone not on the staff yet. Never choose between `options` yourself." },
                "fields": { "type": "array", "items": { "type": "string", "enum": ["joined", "last_day"] }, "description": "What to take over from `changes`. Leave it out for `new`, or to only remember who it is." },
                "name": text("Only for `new`: another name when someone has this one already. Default: `called`."),
            });
            json!({
                "staff": who("Name or id of a person."), "name": text("At most 40 characters, not the name of another person."), "joined": text("First day at the company, YYYY-MM-DD."),
                "last_day": { "type": ["string", "null"], "description": "Last day at the company, or null for none: that takes back one that is set." },
                "weekdays": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": 7 }, "description": "1 is Monday, 7 is Sunday. Default: 1 to 5." }, "starts": text("HH:MM, default 09:00."), "ends": text("HH:MM, default 18:00."),
                "used": { "type": "number", "description": "For a new person: days of annual leave used before." }, "people": many(person, &["id", "staff"], "The people the user picked."),
            })
        },
        acts: &[
            Act { name: "save_staff", does: "Adds a person (`name` and `joined`), or changes the given fields of the one in `staff`. Counts and annual leave follow at once, for past days too. Returns whose days left changed.", may: &["staff", "name", "joined", "last_day", "weekdays", "starts", "ends", "used"], covers: &["staff.save"], ..ACT },
            Act { name: "take_hr", does: "Takes over what the user picked from attendance_leave_from_hr, 1 to 100 people. New staff work Monday to Friday, 09:00 to 18:00, until save_staff changes that. Returns whose days left changed.", needs: &["people"], covers: &["hr.take"], ..ACT },
            Act { name: "delete_staff", does: "Removes a person with all records, leaves and corrections. For someone who left the company, set `last_day` with save_staff instead.", needs: &["staff"], asks: true, covers: &["staff.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_HOLIDAYS,
        does: "Changes the days off for everyone.",
        props: || json!({ "holidays": many(json!({ "day": text("YYYY-MM-DD"), "name": text("At most 40 characters. Left out, a day off keeps the name it has.") }), &["day"], "The days."), "day": text("YYYY-MM-DD.") }),
        acts: &[
            Act { name: "put_holidays", does: "Adds days off for everyone, or renames them. Returns whose days left changed.", needs: &["holidays"], covers: &["holiday.save"], ..ACT },
            Act { name: "remove_holiday", does: "Makes a day off a normal day again. Returns whose days left changed.", needs: &["day"], covers: &["holiday.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_ISSUES,
        does: "Changes what is listed as still to look into.",
        props: || json!({ "issue": text("`id` of an issue from attendance_leave_month."), "on": flag("True hides it.") }),
        acts: &[Act { name: "seen", does: "Hides an issue that is right as it is, or shows it again. Only of the kinds absent, leave_work, week and holiday; the sums do not change.", needs: &["issue", "on"], covers: &["seen"], ..ACT }],
    },
    Edit {
        name: SETTINGS,
        does: "Changes the rules.",
        props: || {
            json!({
                "basis": one(&["joined", "fiscal", "none"], "Annual leave by the first day, by the calendar year, or only by corrections."), "round": one(&["exact", "half"], "The first calendar year as it is, or up to half days."),
                "grace": { "type": "integer", "minimum": 0, "maximum": 120, "description": "Minutes before late or early counts." }, "auto_rest": flag("Takes off 30 minutes past 4 hours and 60 past 8."),
                "week_limit": { "type": "integer", "minimum": 0, "maximum": 168, "description": "Hours a week, 0 for none." },
            })
        },
        acts: &[Act { name: "set_settings", does: "Changes the given rules everything is counted by.", may: &["basis", "round", "grace", "auto_rest", "week_limit"], asks: true, seen: &["settings.save"], ..ACT }],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up company to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load_sample", does: "Fills in a made-up company to look around. Refused when there is any staff.", covers: &["sample.load"], ..ACT },
            Act { name: "clear_sample", does: "Removes the made-up company. What the user added stays.", asks: true, covers: &["sample.clear"], ..ACT },
        ],
    },
];

const PASTED: &str = "The assistant is given such a text in the conversation, reads it itself and puts in what is there with attendance_leave_edit_records and attendance_leave_edit_leave.";

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("record.restore", "Puts back the record the person has just removed on the screen. The assistant writes it again with attendance_leave_edit_records."),
    ("adjust.restore", "Puts back the correction the person has just removed on the screen. The assistant makes it again with attendance_leave_edit_adjustments."),
    ("input.save", "Keeps the text the person is writing in the box to paste into."),
    ("read", "Has the text in the box read into a table for the person to look over. {pasted}"),
    ("read.file", "Reads a file the person picked on the screen into the same table. {pasted}"),
    ("read.stop", "Stops that reading."),
    ("read.resume", "Goes on with a reading that was stopped or cut off."),
    ("draft.set", "Corrects a row of what was read, before the person puts it in. {pasted}"),
    ("draft.link", "Tells who a name in what was read is, before the person puts it in. {pasted}"),
    ("draft.drop", "Takes a row out of what was read, before the person puts it in. {pasted}"),
    ("draft.clear", "Throws away what was read before the person put it in. {pasted}"),
    ("draft.apply", "Puts in what was read, once the person has looked it over on the screen. {pasted}"),
    ("undo", "Takes back what the person has just put in from the table on the screen. The assistant corrects or removes single records and requests."),
    ("export", "Writes a file for the app to ask where to save it. The assistant reads the same rows with attendance_leave_month, attendance_leave_records and attendance_leave_requests."),
];
/// Of those, what a person must allow.
const LEFT_OUT_ASKS: &[&str] = &["draft.clear"];

/// One table of the storage. `why` says what no tool reads or changes.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: &[Table] = &[
    Table { name: "settings", reads: &[SETUP, FROM_HR], changes: &[SETTINGS, SAMPLE], why: "It also holds the text a person pasted and is still looking over. The assistant is given such a text in the conversation." },
    Table { name: "staff", reads: &[SETUP], changes: &[EDIT_STAFF, SAMPLE], why: "" },
    Table { name: "records", reads: &[RECORDS, MONTH, MONTH_WORK], changes: &[EDIT_RECORDS, EDIT_STAFF, SAMPLE], why: "" },
    Table { name: "leaves", reads: &[REQUESTS, RECORDS, BALANCE], changes: &[EDIT_LEAVE, EDIT_STAFF, SAMPLE], why: "" },
    Table { name: "adjustments", reads: &[BALANCE], changes: &[EDIT_ADJUSTMENTS, EDIT_STAFF, SAMPLE], why: "" },
    Table { name: "holidays", reads: &[SETUP], changes: &[EDIT_HOLIDAYS, SAMPLE], why: "" },
    Table { name: "seen", reads: &[MONTH], changes: &[EDIT_ISSUES, EDIT_STAFF, SAMPLE], why: "It holds only which issues are hidden: they are left out of `issues`." },
    Table { name: "links", reads: &[FROM_HR, MONTH_WORK], changes: &[EDIT_STAFF], why: "" },
    Table { name: "draft", reads: &[], changes: &[SAMPLE], why: "What was read out of a pasted text, with the lines it was read from: other people's messages, and reasons for leave nobody has checked yet. It becomes attendance only when the person puts it in, and from then on the tools read it." },
    Table { name: "reviews", reads: &[], changes: &[TIDY, SAMPLE], why: "The last summary of a month the AI wrote. attendance_leave_tidy gives it to the assistant as soon as it is written. A kept one may be older than the records, so it is made again instead of read." },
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

fn who(about: &str) -> Value {
    json!({ "type": ["string", "integer"], "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn one(list: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": list, "description": about })
}

fn many(item: Value, need: &[&str], about: &str) -> Value {
    json!({ "type": "array", "items": schema(item, need), "minItems": 1, "maxItems": MOST, "description": about })
}

fn month() -> Value {
    text("YYYY-MM. Default: this month, or the last one while only that has records.")
}

// ---------- what the app is told ----------

impl Read {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "inputSchema": schema((self.props)(), self.needs), "annotations": { "readOnlyHint": !self.makes }, "covers": self.covers })
    }
}

impl Act {
    fn line(&self) -> String {
        let named = |says: &str, all: &[&str]| if all.is_empty() { String::new() } else { format!(" {says} `{}`.", all.join("`, `")) };
        format!("- `{}`: {}{}{}{}", self.name, self.does, named("Needs", self.needs), named("May take", self.may), if self.asks { " The user approves it on a card." } else { "" })
    }
}

impl Edit {
    /// None where nothing is left to do: outside the app no card can be shown.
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
        let lines: Vec<String> = acts.iter().map(|a| a.line()).collect();
        let mut edit = json!({ "name": self.name, "description": format!("{}\n{}", self.does, lines.join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": sorted(acts.iter().flat_map(|a| a.covers.iter().chain(a.seen)).copied()) });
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
        fits(&schema(Value::Object(props), act.needs), args, "", &format!("`{name}`"))?;
        match act.needs.iter().find(|k| given(args, k).is_none()) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

fn sorted<'a>(all: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut all: Vec<&str> = all.collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// `outside`: for assistants outside the app, where no card can be shown and no model can be asked.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = READS.iter().filter(|r| !outside || !r.makes).map(Read::json).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let asks = sorted(EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).chain(LEFT_OUT_ASKS).copied());
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why.replace("{pasted}", PASTED)))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

// ---------- what a call may hold ----------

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
    let mut args = if args.is_null() { json!({}) } else { meant(&tool["inputSchema"], args) };
    // Null has a meaning only for the action that takes it.
    let act = EDITS.iter().filter(|e| e.name == name).flat_map(|e| e.acts).find(|a| args["action"] == a.name);
    if let Some((act, args)) = act.zip(args.as_object_mut()) {
        args.retain(|k, v| !v.is_null() || act.needs.iter().chain(act.may).any(|n| n == k));
    }
    args
}

/// Refuses what a reading tool does not take. What it needs, the tool says itself.
pub fn may_read(name: &str, args: &Value, outside: bool) -> Out<()> {
    let tool = READS.iter().find(|r| r.name == name && !(outside && r.makes)).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    fits(&schema((tool.props)(), &[]), args, "", name)
}

/// Refuses what the schema does not take: an argument nobody reads would look as if it had been followed.
/// `at` is where `v` stands in the call, and empty for the call itself.
fn fits(of: &Value, v: &Value, at: &str, call: &str) -> Out<()> {
    let here = if at.is_empty() { call.to_string() } else { format!("`{at}`") };
    let no = |why: String| Err(tell(format!("{here} {why}. Nothing was done.")));
    let is = |kind: &str| match kind {
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => false,
    };
    let kinds: Vec<&str> = of["type"].as_str().into_iter().chain(of["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(k)) {
        return no(format!("must be of type {}", kinds.join(" or ")));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        return no(format!("must be one of: {}", all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
    }
    if let Some(n) = v.as_i64() {
        let (least, most) = (of["minimum"].as_i64().unwrap_or(i64::MIN), of["maximum"].as_i64().unwrap_or(i64::MAX));
        if !(least..=most).contains(&n) {
            return no(if most == i64::MAX { format!("must be {least} or more") } else { format!("must be from {least} to {most}") });
        }
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (of["minItems"].as_u64().unwrap_or(0) as usize, of["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
        if !(least..=most).contains(&list.len()) {
            return no(format!("must hold {least} to {most}"));
        }
        for (n, one) in list.iter().enumerate() {
            fits(&of["items"], one, &format!("{at}[{n}]"), call)?;
        }
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    for (k, one) in given {
        match of["properties"].get(k) {
            Some(p) => fits(p, one, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, call)?,
            None => return no(format!("does not take `{k}`")),
        }
    }
    match of["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v.get(*k).is_none()) {
        Some(k) => no(format!("needs `{k}`")),
        None => Ok(()),
    }
}
