//! What an assistant can do here: the same data and actions as the screen, with the same checks. What cannot be taken back shows a
//! card first. The card and the work are one plan, made again when it runs: when what it would touch is no longer what the card
//! showed, nothing happens.
use crate::accrual::{self, Balance};
use crate::app::App;
use crate::book::{Basis, Book, Leave, Rules, Staff, Stage};
use crate::export::kind_name;
use crate::form::{self, Bad, given, number};
use crate::judge::{self, Month, cell};
use crate::record::{self, Rec, Records};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::text::Texts;
use crate::{day, hr, issue, leave, review, sample, setup, share, staff, state, words};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const MONTH: &str = "attendance_leave_month";
const RECORDS: &str = "attendance_leave_records";
const BALANCE: &str = "attendance_leave_balance";
const ACCRUAL: &str = "attendance_leave_accrual";
const REQUESTS: &str = "attendance_leave_requests";
const SETUP: &str = "attendance_leave_setup";
const TIDY: &str = "attendance_leave_tidy";
const FROM_HR: &str = "attendance_leave_from_hr";
const EDIT: &str = "attendance_leave_edit";
const MONTH_WORK: &str = "attendance_leave_month_work";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [MONTH_WORK];

/// Days of one look at the records.
const PERIOD: i64 = 92;
const MOST: usize = 100;
/// Things named on a card.
const NAMED: usize = 5;
const FIELDS: [&str; 7] = ["staff", "day", "came", "went", "next", "rest", "note"];

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false }
}

const fn asks(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: true }
}

const ACTS: [Act; 17] = [
    act("put_records", "Writes when people came and left. Only empty fields are filled: a day that already has another value is left as it is and named in `conflicts`.", &["records"], &[]),
    asks("replace_records", "Writes over what a day already has, only when the user wants the kept value changed. Fields that are left out stay.", &["records"], &[]),
    asks("delete_record", "Removes the record of one person and day.", &["staff", "day"], &[]),
    act("request_leave", "Asks for leave. It waits for approval. Returns the days left before and after.", &["staff", "kind", "from"], &["to", "label", "reason"]),
    act("change_leave", "Changes the given fields of a request that still waits. With `from` and no `to` it keeps its length.", &["id"], &["staff", "kind", "from", "to", "label", "reason"]),
    asks("decide_leave", "Approves, rejects or cancels 1 to 100 leaves, one by one by day. What cannot be done is left and named in `failed`. Only waiting ones can be approved or rejected; an approved one can be cancelled.", &["ids", "decision"], &["why"]),
    act("adjust", "Corrects someone's annual leave: `add` gives days, `used` counts days as used before this plugin.", &["staff", "sign", "days"], &["day", "until", "note"]),
    asks("delete_adjustment", "Removes one correction.", &["id"], &[]),
    act("save_staff", "Adds a person (`name` and `joined`), or changes the given fields of the one in `staff`. Counts and annual leave follow at once, for past days too. Returns whose days left changed.", &[], &["staff", "name", "joined", "last_day", "weekdays", "starts", "ends", "used"]),
    act("take_hr", "Takes over what the user picked from attendance_leave_from_hr, 1 to 100 people. New staff work Monday to Friday, 09:00 to 18:00, until save_staff changes that. Returns whose days left changed.", &["people"], &[]),
    asks("delete_staff", "Removes a person with all records, leaves and corrections. For someone who left the company, set `last_day` with save_staff instead.", &["staff"], &[]),
    act("put_holidays", "Adds days off for everyone, or renames them. Returns whose days left changed.", &["holidays"], &[]),
    act("remove_holiday", "Makes a day off a normal day again. Returns whose days left changed.", &["day"], &[]),
    act("seen", "Hides an issue that is right as it is, or shows it again. Only of the kinds absent, leave_work, week and holiday; the sums do not change.", &["issue", "on"], &[]),
    asks("set_settings", "Changes the given rules everything is counted by.", &[], &["basis", "round", "grace", "auto_rest", "week_limit"]),
    act("load_sample", "Fills in a made-up company to look around. Refused when there is any staff.", &[], &[]),
    asks("clear_sample", "Removes the made-up company. What the user added stays.", &[], &[]),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

// ---------- the list ----------

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn all_fields() -> Value {
    let who = json!({ "type": ["string", "integer"], "description": "Name or id of a person." });
    let time = |about: &str| json!({ "type": ["string", "null"], "description": about });
    let record = schema(json!({
        "staff": who, "day": text("YYYY-MM-DD, the day the work began."), "came": time("HH:MM"), "went": time("HH:MM. Earlier than `came`: on the next day."),
        "next": { "type": "boolean", "description": "`went` is on the next day. Leave it out to have that worked out; false refuses a `went` earlier than `came`." }, "rest": { "type": ["integer", "null"], "minimum": 0, "description": "Minutes of rest, only when they are known. Otherwise worked out." }, "note": time("At most 200 characters."),
    }), &["staff", "day"]);
    json!({
        "records": { "type": "array", "minItems": 1, "maxItems": MOST, "items": record },
        "staff": who, "day": text("YYYY-MM-DD. For adjust: the day it counts from or was used, default today."),
        "kind": { "type": "string", "enum": ["annual", "am", "pm", "other"], "description": "`annual` takes 1 day of annual leave for each workday, `am` (morning off) and `pm` (afternoon off) 0.5, `other` none." },
        "label": text("Name of an `other` leave, such as sick leave."), "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD. Default: the same day."), "reason": text("At most 200 characters."),
        "id": { "type": "integer", "description": "Of a request from attendance_leave_requests, or for delete_adjustment of a correction from attendance_leave_balance." },
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of requests, from attendance_leave_requests." },
        "decision": { "type": "string", "enum": ["approved", "rejected", "cancelled"] }, "why": text("Why it is rejected."),
        "sign": { "type": "string", "enum": ["add", "used"] }, "days": { "type": "number", "description": "0.01 to 365, at most two decimals." }, "until": text("Last day added days can be used on. Default: a year."), "note": text("At most 200 characters."),
        "name": text("At most 40 characters, not the name of another person."), "joined": text("First day at the company, YYYY-MM-DD."), "last_day": { "type": ["string", "null"], "description": "Last day at the company, or null." },
        "weekdays": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": 7 }, "description": "1 is Monday, 7 is Sunday. Default: 1 to 5." }, "starts": text("HH:MM, default 09:00."), "ends": text("HH:MM, default 18:00."),
        "used": { "type": "number", "description": "For a new person: days of annual leave used before." },
        "people": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(json!({
            "id": text("`id` of a person from attendance_leave_from_hr."), "staff": { "type": ["integer", "string"], "description": "`staff` of the row or of the option the user says it is, or `new` for someone not on the staff yet. Never choose between `options` yourself." },
            "fields": { "type": "array", "items": { "type": "string", "enum": ["joined", "last_day"] }, "description": "What to take over from `changes`. Leave it out for `new`, or to only remember who it is." },
            "name": text("For `new`: another name when someone has this one already. Default: `called`."),
        }), &["id", "staff"]) },
        "holidays": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(json!({ "day": text("YYYY-MM-DD"), "name": text("At most 40 characters.") }), &["day"]) },
        "issue": text("`id` of an issue from attendance_leave_month."), "on": { "type": "boolean", "description": "True hides it." },
        "basis": { "type": "string", "enum": ["joined", "fiscal", "none"], "description": "Annual leave by the first day, by the calendar year, or only by corrections." },
        "round": { "type": "string", "enum": ["exact", "half"], "description": "The first calendar year as it is, or up to half days." },
        "grace": { "type": "integer", "minimum": 0, "maximum": 120, "description": "Minutes before late or early counts." }, "auto_rest": { "type": "boolean", "description": "Takes off 30 minutes past 4 hours and 60 past 8." },
        "week_limit": { "type": "integer", "minimum": 0, "maximum": 168, "description": "Hours a week, 0 for none." },
    })
}

/// `outside`: for assistants outside the app, where no card can be shown and no model can be asked.
pub fn list(outside: bool) -> Vec<Value> {
    let who = json!({ "type": ["string", "integer"], "description": "Name or id of a person. Default: everyone." });
    let look = |name: &str, about: &str, props: Value, need: &[&str]| json!({ "name": name, "description": about, "inputSchema": schema(props, need), "annotations": { "readOnlyHint": true } });
    let month = text("YYYY-MM. Default: this month, or the last one while only that has records.");
    let mut out = vec![
        look(MONTH, "One month of attendance: for each person the workdays, days they came, hours worked and overtime, times late and left early, days absent, missing times and days of leave. Also `issues`, what is still to look into, each with an `id`; requests that wait and annual leave that is short are of all months. `judged_until`: absences are only told up to this day.",
            json!({ "month": month, "staff": who }), &[]),
        look(RECORDS, "Each day of one person: `state` (done, working, no_in and no_out: a time is missing, absent, leave, leave_work: came while on leave, off, off_work: came on a day off, out: not at the company, blank: nothing known), the planned and real times, hours worked, overtime, minutes late and early, notes.",
            json!({ "staff": { "type": ["string", "integer"], "description": "Name or id of a person." }, "from": text("YYYY-MM-DD"), "to": text("YYYY-MM-DD, at most 92 days in all.") }), &["staff", "from", "to"]),
        look(BALANCE, "Annual leave as it stands on a day: granted, used, waiting (`pending`), `left`, `free` (left without what waits), `short`, the grants with the last day of each, and the corrections. Worked out by the Korean Labor Standards Act; attendance under 80% is not taken into account.",
            json!({ "staff": who, "as_of": text("YYYY-MM-DD. Default: today.") }), &[]),
        look(ACCRUAL, "How many days of annual leave someone who joined on a day has on another day, by the Korean Labor Standards Act. Nothing is kept.",
            json!({ "joined": text("YYYY-MM-DD"), "as_of": text("YYYY-MM-DD. Default: today."), "basis": { "type": "string", "enum": ["joined", "fiscal"], "description": "Default: the one set in the plugin." }, "round": { "type": "string", "enum": ["exact", "half"] } }), &["joined"]),
        look(REQUESTS, "Requests for leave with their `id`, days, reason and state. Those that wait come first, then the latest.",
            json!({ "staff": who, "state": { "type": "string", "enum": ["pending", "approved", "rejected", "cancelled"] }, "from": text("Only leave on or after this day, YYYY-MM-DD."), "to": text("Only leave on or before this day, YYYY-MM-DD.") }), &[]),
        look(SETUP, "The staff with their first day, workdays and hours, the days off, the rules, and whether the made-up sample is in (`sample`).", json!({}), &[]),
        look(FROM_HR, "Where the staff here differ from the employees of the HR records plugin: `new` is not here yet, `change` has another first or last day, `who` has the same name as the people in `options` and only the user knows which of them it is, or that it is someone new. Empty when nothing differs or that plugin is not there. `read_on`: it did not answer now, this is from that day.", json!({}), &[]),
        look(MONTH_WORK, "What one calendar month came to for each person, always without the made-up sample: what another plugin works out pay from. `worked` and the `minutes` of `overtime` and `day_off_work` are minutes, day by day; `leave`, `other_leave`, `absent`, `nights`, `leave_worked` and `missing` are days. `leave_worked` and `missing` days are in neither list. `from` is who the person is in the HR records plugin, and `until` the last day with a record. Never turn it into pay. For how the month went, lateness or what is still to look into, use attendance_leave_month.",
            json!({ "month": text("YYYY-MM.") }), &["month"]),
    ];
    if !outside {
        out.push(json!({ "name": TIDY, "annotations": { "readOnlyHint": false }, "inputSchema": schema(json!({ "month": month }), &[]),
            "description": "Has the plugin's AI sum up a month: a short summary, what to look into first, and a message to ask each person about what is open. Nothing is sent. It is kept on the plugin's screen. It takes up to 3 minutes." }));
    }
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let all = all_fields();
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT, "description": format!("Changes attendance and leave.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
        "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    out.push(edit);
    out
}

// ---------- arguments ----------

fn known_fields(args: &Value, known: &[&str], what: &str) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(k, _)| !known.contains(&k.as_str())) {
        Some((k, _)) => Err(tell(format!("{what} does not take `{k}`. It takes: {}", known.join(", ")))),
        None => Ok(()),
    }
}

fn a_day(args: &Value, k: &str) -> Out<Option<NaiveDate>> {
    given(args, k).map(|v| form::date(v).ok_or_else(|| tell(format!("`{k}` must be a real day as YYYY-MM-DD")))).transpose()
}

fn names<'a>(of: impl Iterator<Item = &'a Staff>) -> String {
    let all: Vec<String> = of.take(20).map(|s| format!("{} (id {})", s.name, s.id)).collect();
    if all.is_empty() { "nobody yet".into() } else { all.join(", ") }
}

/// By id, by the whole name, or by a part of it that only one person has.
fn person<'a>(b: &'a Book, v: &Value) -> Out<&'a Staff> {
    let name = v.as_str().unwrap_or_default().trim();
    let by_id = v.as_i64().and_then(|id| b.person(id));
    if let Some(s) = by_id.or_else(|| words::person(&b.staff, name)).or_else(|| b.person(name.parse().ok()?)) {
        return Ok(s);
    }
    let part = words::key(words::bare(name));
    let like: Vec<&Staff> = b.staff.iter().filter(|s| !part.is_empty() && words::key(&s.name).contains(&part)).collect();
    match like[..] {
        [one] => Ok(one),
        [] => Err(tell(format!("There is no `staff` {v}. There are: {}", names(b.staff.iter())))),
        _ => Err(tell(format!("`staff` {v} can be more than one person: {}. Ask the user who is meant, or give the id.", names(like.into_iter())))),
    }
}

fn someone<'a>(b: &'a Book, args: &Value) -> Out<Option<&'a Staff>> {
    given(args, "staff").map(|v| person(b, v)).transpose()
}

/// A text key of the screen, in English.
fn reason(key: &str, vars: &Value) -> String {
    let n = &vars["n"];
    match key {
        "bad.name_empty" => "a name is needed".into(),
        "bad.name_long" => "at most 40 characters".into(),
        "bad.name_taken" => "another person has this name. Add something to tell them apart".into(),
        "bad.day" => "must be a real day as YYYY-MM-DD".into(),
        "bad.future" => "this day has not come yet".into(),
        "bad.last_before_joined" => "is before the first day at the company".into(),
        "bad.weekdays" => "needs at least one number from 1 (Monday) to 7 (Sunday)".into(),
        "bad.time" => "must be HH:MM".into(),
        "bad.no_times" => "needs `came` or `went`".into(),
        "bad.stay_long" => "leaving is more than 24 hours after coming".into(),
        "bad.went_early" => "is not later than `came`: set `next` to true if it was on the next day".into(),
        "bad.rest" => "must be minutes, 0 or more".into(),
        "bad.rest_long" => "the rest is as long as the stay or longer".into(),
        "bad.note_long" => "at most 200 characters".into(),
        "bad.staff_empty" | "bad.person" => "must be a person of the staff".into(),
        "bad.label_empty" => "an `other` leave needs a `label`, such as sick leave".into(),
        "bad.range" => "the last day is before the first".into(),
        "bad.range_long" => "at most 366 days at once".into(),
        "bad.no_workday" => "there is no workday of this person in these days".into(),
        "bad.overlap" => format!("it meets a leave from {} to {}", s(vars, "from"), s(vars, "to")),
        "bad.short" => format!("{n} days of annual leave are missing for it"),
        "bad.not_pending" => "it is not waiting any more".into(),
        "bad.days" => "must be from 0.01 to 365 with at most two decimals".into(),
        "bad.grace" => "must be from 0 to 120 minutes".into(),
        "bad.week_limit" => "must be from 0 to 168 hours".into(),
        "error.gone" => "it is not there (any more)".into(),
        "error.has_staff" => "there is staff already, so the sample was not added".into(),
        "error.storage" => "it could not be saved on this computer".into(),
        "error.take" => "a row was taken over already, is gone, or has no such field or option. Look with attendance_leave_from_hr again".into(),
        "error.busy" => "a text is being read now. Try again when it is done".into(),
        "error.failed" => "it did not work. Check the arguments, or try again later".into(),
        other => other.into(),
    }
}

fn reasons(bad: &Bad) -> String {
    bad.iter().map(|(k, v)| format!("`{k}`: {}", reason(v["key"].as_str().unwrap_or_default(), &v["vars"]))).collect::<Vec<_>>().join("; ")
}

/// What a function of the screen returned, unless it named a wrong field.
fn right(out: Value) -> Rpc {
    match out["bad"].as_object() {
        Some(bad) => Err(tell(format!("{}. Nothing was changed.", reasons(bad)))),
        None => Ok(out),
    }
}

fn in_english(e: Fault) -> Fault {
    if e.1.starts_with("error.") || e.1.starts_with("bad.") {
        let said = reason(&e.1, &Value::Null);
        return tell(said[..1].to_uppercase() + &said[1..] + ".");
    }
    e
}

// ---------- looking ----------

fn month(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &["month", "staff"], MONTH)?;
    if given(args, "month").is_some_and(|m| m.as_str().and_then(day::read_month).is_none()) {
        return Err(tell("`month` must be YYYY-MM"));
    }
    let c = app.db()?;
    let first = state::month(&c, args["month"].as_str(), now)?;
    let b = Book::load(&c)?;
    let only = someone(&b, args)?.map(|s| s.id);
    let r = judge::records(&c, &b, first)?;
    let m = Month::of(&b, &r, first, now);
    let mut issues = issue::list(&b, &r, &m, now);
    issues.retain(|i| only.is_none_or(|id| i["staff"] == id || i["staff"].is_null()));
    for i in issues.iter_mut().filter(|i| i["kind"] == "week") {
        i["worked"] = json!(day::write_length(i["worked"].as_i64().unwrap_or(0)));
    }
    let rows: Vec<Value> = m.lines.iter().filter(|l| only.is_none_or(|id| l.staff.id == id)).map(|l| {
        let mut v = l.sum.json();
        v["staff"] = json!(l.staff.id);
        v["name"] = json!(l.staff.name);
        v["worked"] = json!(day::write_length(l.sum.worked));
        v["overtime"] = json!(day::write_length(l.sum.extra));
        v.as_object_mut().map(|o| o.remove("extra"));
        v
    }).collect();
    let said = format!("{} in {}, {} to look into.", count(rows.len(), "person").replace("persons", "people"), day::write_month(first), count(issues.len(), "issue"));
    done(said, json!({
        "month": day::write_month(first), "today": day::write(now.date()), "judged_until": r.judged(first, now.date()).map(|x| day::write(x.1)), "sums": rows, "issues": issues, "sample": sample::there(&c)?,
    }))
}

fn month_work(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &["month"], MONTH_WORK)?;
    if args["month"].as_str().and_then(day::read_month).is_none() {
        return Err(tell("`month` must be YYYY-MM"));
    }
    let found = share::month_work(app, args, now)?;
    let n = found["people"].as_array().map_or(0, Vec::len);
    done(format!("{} in {}, without the sample.", count(n, "person").replace("persons", "people"), s(&found, "month")), found)
}

fn records(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &["staff", "from", "to"], RECORDS)?;
    let c = app.db()?;
    let b = Book::load(&c)?;
    let who = someone(&b, args)?.ok_or_else(|| tell("`staff` is needed: a name or an id"))?;
    let (from, to) = a_day(args, "from")?.zip(a_day(args, "to")?).ok_or_else(|| tell("`from` and `to` are needed, as YYYY-MM-DD"))?;
    if to < from || day::days(from, to) >= PERIOD {
        return Err(tell(format!("`to` must be the same day as `from` or later, and the period at most {PERIOD} days")));
    }
    let r = Records::load(&c, from, to)?;
    let days: Vec<Value> = day::each(from, to).map(|d| {
        let x = cell(&b, &r, who, d, now);
        let mut v = x.json();
        v["weekday"] = json!(day::weekday_name(d));
        v["worked"] = json!(x.worked.map(day::write_length));
        v["overtime"] = json!((x.extra > 0).then(|| day::write_length(x.extra)));
        v["holiday"] = json!(b.holidays.get(&d).map(|h| &h.0));
        if let Some(o) = v.as_object_mut() {
            o.retain(|k, x| !["has", "extra"].contains(&k.as_str()) && !x.is_null() && x != "" && x != false && *x != 0 && x.as_array().is_none_or(|a| !a.is_empty()));
        }
        v
    }).collect();
    done(format!("{} from {} to {}.", who.name, day::write(from), day::write(to)), json!({ "staff": who.id, "name": who.name, "days": days }))
}

fn balance(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &["staff", "as_of"], BALANCE)?;
    let b = Book::load(&app.db()?)?;
    let as_of = a_day(args, "as_of")?.unwrap_or(now.date());
    let only = someone(&b, args)?;
    let rows: Vec<Value> = b.staff.iter().filter(|s| only.is_none_or(|o| o.id == s.id)).map(|s| Balance::of(&b, s, as_of).json(b.rules.basis)).collect();
    let said = match (&rows[..], only) {
        ([one], Some(s)) => format!("{} has {} days left on {}, {} free to ask for.", s.name, one["left"], day::write(as_of), one["free"]),
        _ => format!("Annual leave of {} on {}.", count(rows.len(), "person").replace("persons", "people"), day::write(as_of)),
    };
    done(said, json!({ "as_of": day::write(as_of), "basis": b.rules.basis.name(), "balances": rows }))
}

fn accrue(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &["joined", "as_of", "basis", "round"], ACCRUAL)?;
    let joined = a_day(args, "joined")?.ok_or_else(|| tell("`joined` is needed, as YYYY-MM-DD"))?;
    let as_of = a_day(args, "as_of")?.unwrap_or(now.date());
    let kept = Book::load(&app.db()?)?.rules;
    let basis = match given(args, "basis") {
        Some(v) => v.as_str().and_then(Basis::read).filter(|b| *b != Basis::None).ok_or_else(|| tell("`basis` must be joined or fiscal"))?,
        None if kept.basis == Basis::None => Basis::Joined,
        None => kept.basis,
    };
    let rules = Rules { basis, half: args["round"].as_str().map_or(kept.half, |r| r == "half"), ..kept };
    let days = number(accrual::granted(joined, None, &rules, as_of));
    done(format!("{days} days on {}.", day::write(as_of)), json!({ "joined": day::write(joined), "as_of": day::write(as_of), "basis": basis.name(), "granted": days }))
}

fn requests(app: &App, args: &Value) -> Rpc {
    known_fields(args, &["staff", "state", "from", "to"], REQUESTS)?;
    let b = Book::load(&app.db()?)?;
    let only = someone(&b, args)?.map(|s| s.id);
    let stage = given(args, "state").map(|v| v.as_str().and_then(Stage::read).ok_or_else(|| tell("`state` must be pending, approved, rejected or cancelled"))).transpose()?;
    let (from, to) = (a_day(args, "from")?, a_day(args, "to")?);
    let wanted = |l: &&Leave| only.is_none_or(|id| l.staff == id) && stage.is_none_or(|s| l.stage == s) && from.is_none_or(|d| l.last >= d) && to.is_none_or(|d| l.first <= d);
    let found: Vec<&Leave> = state::leaves(&b).into_iter().filter(wanted).collect();
    let shown: Vec<Value> = found.iter().take(300).map(|l| b.leave_json(l)).collect();
    done(format!("{}.", count(found.len(), "request")), json!({ "requests": shown, "more": found.len().saturating_sub(300) }))
}

fn setup_of(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &[], SETUP)?;
    let c = app.db()?;
    let b = Book::load(&c)?;
    let staff = b.staff.iter().map(|s| staff::json(&c, &b, s, now)).collect::<Out<Vec<Value>>>()?;
    done(format!("{} on the staff.", count(staff.len(), "person").replace("persons", "people")), json!({ "staff": staff, "holidays": state::holidays(&b), "settings": b.rules.json(), "sample": sample::there(&c)? }))
}

fn from_hr(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &[], FROM_HR)?;
    let v = hr::read(app, now)?;
    let rows = v["rows"].as_array().cloned().unwrap_or_default();
    done(format!("{} differ from HR records.", count(rows.len(), "person").replace("persons", "people")), json!({ "people": rows, "same": v["same"], "read_on": v["read_on"] }))
}

fn tidy(app: &App, args: &Value, now: NaiveDateTime) -> Rpc {
    known_fields(args, &["month"], TIDY)?;
    if given(args, "month").is_some_and(|m| m.as_str().and_then(day::read_month).is_none()) {
        return Err(tell("`month` must be YYYY-MM"));
    }
    let month = day::write_month(state::month(&app.db()?, args["month"].as_str(), now)?);
    let v = review::wait(app, &json!({ "month": month })).map_err(|_| tell(format!("{month} could not be summed up: there is no staff in it, or the AI did not answer. attendance_leave_month still has the sums and the issues.")))?;
    let mut said = json!({ "month": month, "summary": v["summary"], "todos": v["todos"], "messages": v["messages"] });
    if v["hidden"] == true {
        said["note"] = json!("The summary was left out: it had numbers that are not in the data.");
    }
    done(format!("{month} is summed up. The messages are not sent."), said)
}

// ---------- changing ----------

/// The action a call names, once its arguments fit it.
fn act_of(args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.each_ref().map(|a| a.name).join(", "))))?;
    let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
    known_fields(args, &[&["action"], takes.as_slice()].concat(), &format!("`{name}`"))?;
    match act.needs.iter().find(|k| given(args, k).is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
    }
}

fn a_list<'a>(args: &'a Value, k: &str) -> Out<&'a Vec<Value>> {
    args[k].as_array().filter(|a| (1..=MOST).contains(&a.len())).ok_or_else(|| tell(format!("`{k}` must be a list of 1 to {MOST}")))
}

/// Writes only where nothing is. A day with another value is told and left.
fn put_records(c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let (mut put, mut same, mut conflicts) = (vec![], 0, vec![]);
    for (n, v) in a_list(args, "records")?.iter().enumerate() {
        let wrong = |why: String| tell(format!("`records[{n}]`: {why}. Nothing was written."));
        known_fields(v, &FIELDS, "a record").map_err(|e| wrong(e.1))?;
        let who = person(&b, &v["staff"]).map_err(|e| wrong(e.1))?;
        let (on, g) = read_record(v, now).map_err(|bad| wrong(reasons(&bad)))?;
        let was = record::get(c, who.id, on)?;
        let (state, after) = record::over(was.as_ref(), who.id, on, &g).map_err(|bad| wrong(reasons(&bad)))?;
        match state {
            "same" => same += 1,
            "change" => conflicts.push(json!({ "name": who.name, "kept": was.map(|w| w.json()), "asked": after.json() })),
            _ => {
                record::put(c, &after)?;
                put.push(json!({ "name": who.name, "record": after.json() }));
            }
        }
    }
    let left = if conflicts.is_empty() { String::new() } else { format!(" {} already with other values: left as they are. Ask the user, then use replace_records.", count(conflicts.len(), "day")) };
    done(format!("{} written.{left}", count(put.len(), "record")), json!({ "written": put, "already_there": same, "conflicts": conflicts }))
}

fn read_record(v: &Value, now: NaiveDateTime) -> Result<(NaiveDate, record::Given), Bad> {
    let (g, mut wrong) = record::read_fields(v);
    if g.note.chars().count() > record::NOTE {
        wrong.extend(form::bad("note", "bad.note_long"));
    }
    match record::read_day(&v["day"], now) {
        Ok(on) if wrong.is_empty() => Ok((on, g)),
        Ok(_) => Err(wrong),
        Err(bad) => {
            wrong.extend(bad);
            Err(wrong)
        }
    }
}

/// A leave with the names of the tools in place of ids.
fn leave_args(b: &Book, args: &Value) -> Out<Value> {
    let mut v = args.clone();
    if let Some(s) = someone(b, args)? {
        v["staff"] = json!(s.id);
    }
    if given(args, "kind").is_some_and(|k| k.as_str().and_then(crate::book::Kind::read).is_none()) {
        return Err(tell("`kind` must be annual, am, pm or other"));
    }
    Ok(v)
}

fn save_leave(c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let mut v = leave_args(&b, args)?;
    if let Some(id) = args["id"].as_i64() {
        let l = b.leaves.iter().find(|l| l.id == id).ok_or_else(|| tell(format!("There is no request {id}. Find it with attendance_leave_requests.")))?;
        let old = b.leave_json(l);
        for k in ["staff", "kind", "label", "from", "to", "reason"] {
            if v.get(k).is_none_or(Value::is_null) {
                v[k] = old[k].clone();
            }
        }
        // Only the first day moves: the leave keeps its length.
        if let Some(from) = a_day(args, "from")?.filter(|_| given(args, "to").is_none()) {
            v["to"] = json!(day::write(day::plus(from, day::days(l.first, l.last))));
        }
    }
    let out = right(leave::save(c, &v, now)?)?;
    let after = Book::load(c)?;
    let l = after.leaves.iter().find(|l| Some(l.id) == out["id"].as_i64()).map(|l| after.leave_json(l));
    done(format!("The request waits for approval. Days free to ask for: {} before, {} after, on {}.", out["before"], out["after"], s(&out, "as_of")), json!({ "request": l, "before": out["before"], "after": out["after"], "as_of": out["as_of"] }))
}

/// Runs a change that tells whose days left it moves.
fn weighed(c: &Connection, v: &Value, work: impl Fn(&Connection, &Value) -> Rpc) -> Out<(Value, Value)> {
    let mut dry = v.clone();
    dry["dry"] = json!(true);
    let changes = right(work(c, &dry)?)?["changes"].clone();
    Ok((right(work(c, v)?)?, changes))
}

fn change(app: &App, act: &Act, c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let e = app.env();
    let b = Book::load(c)?;
    match act.name {
        "put_records" => put_records(c, args, now),
        "request_leave" | "change_leave" => save_leave(c, args, now),
        "adjust" => {
            let who = person(&b, &args["staff"])?;
            if !["add", "used"].contains(&args["sign"].as_str().unwrap_or_default()) {
                return Err(tell("`sign` must be add or used"));
            }
            let mut v = args.clone();
            v["staff"] = json!(who.id);
            if given(args, "day").is_none() {
                v["day"] = json!(day::write(now.date()));
            }
            let id = right(setup::save_adjustment(c, &v)?)?["id"].clone();
            let after = Book::load(c)?;
            let x = after.person(who.id).map(|s| Balance::of(&after, s, now.date()).left()).unwrap_or(0);
            done(format!("Corrected. {} has {} days left today.", who.name, number(x)), json!({ "id": id, "left": number(x) }))
        }
        "save_staff" => {
            let mut v = args.clone();
            let old = someone(&b, args)?;
            if let Some(s) = old {
                v["id"] = json!(s.id);
                if given(args, "used").is_some() {
                    return Err(tell("`used` is only for a new person. Use the action adjust with `sign` used."));
                }
            }
            let note = e.texts.t(&e.lang, "sample.used_note", &[]);
            let (out, changes) = weighed(c, &v, |c, v| staff::save(c, v, now, &note))?;
            done(if old.is_some() { "Person changed." } else { "Person added." }, json!({ "id": out["id"], "days_left_changed": changes }))
        }
        "take_hr" => {
            let picked = a_list(args, "people")?.iter().map(|p| {
                known_fields(p, &["id", "staff", "fields", "name"], "a person")?;
                Ok(json!({ "id": p["id"], "as": p["staff"], "fields": p["fields"], "name": p["name"] }))
            });
            let (out, changes) = weighed(c, &json!({ "rows": picked.collect::<Out<Vec<_>>>()? }), |c, v| hr::take(c, v, now))?;
            done(format!("{} added, {} changed.", out["added"], out["changed"]), json!({ "matched": out["matched"], "days_left_changed": changes }))
        }
        "put_holidays" => {
            let (out, changes) = weighed(c, &json!({ "rows": a_list(args, "holidays")? }), |c, v| setup::save_holidays(c, v, now, &e.lang))?;
            done(format!("{} kept.", count(out["n"].as_u64().unwrap_or(0) as usize, "day off").replace("day offs", "days off")), json!({ "days_left_changed": changes }))
        }
        "remove_holiday" => {
            let day = a_day(args, "day")?.map(day::write);
            let (_, changes) = weighed(c, &json!({ "day": day }), |c, v| setup::delete_holiday(c, v, now))?;
            done("It is a normal day again.", json!({ "days_left_changed": changes }))
        }
        "seen" => {
            let on = args["on"].as_bool().ok_or_else(|| tell("`on` must be true or false"))?;
            let id = s(args, "issue");
            if issue::seen_staff(&id).is_none() {
                return Err(tell("`issue` must be the id of an issue of the kind absent, leave_work, week or holiday, from attendance_leave_month"));
            }
            setup::seen(c, &id, on)?;
            done(if on { "Hidden from the issues." } else { "Shown again." }, json!({ "issue": id, "on": on }))
        }
        _ => {
            let month = sample::load(c, &e.texts, &e.lang, now)?["month"].clone();
            done("The sample was added. The people in it are made up.", json!({ "month": month }))
        }
    }
}

type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action that asks would do now. The card is in `lang`, the language the person reads.
fn plan(act: &Act, c: &Connection, args: &Value, texts: &Texts, lang: &str, now: NaiveDateTime) -> Out<Plan> {
    let say = |key: &str| texts.t(lang, key, &[]);
    let b = Book::load(c)?;
    let today = now.date();
    let named = |mut lines: Vec<String>| {
        let more = lines.len().saturating_sub(NAMED);
        lines.truncate(NAMED);
        if more > 0 {
            lines.push(texts.t(lang, "card.more", &[("n", more.to_string())]));
        }
        lines.join("\n")
    };
    let times = |r: &Rec| {
        let next = if r.went.is_some_and(|w| w >= day::DAY) { format!(" {}", say("common.next_day_short")) } else { String::new() };
        let time = |t: Option<i64>| t.map_or_else(|| say("draft.empty_time"), day::write_time);
        let rest = r.rest.map(|n| format!(", {} {n}", say("record.rest"))).unwrap_or_default();
        let note = if r.note.is_empty() { String::new() } else { format!(", {}", r.note) };
        format!("{} – {}{next}{rest}{note}", time(r.came), time(r.went))
    };
    let kept = Book::clone(&b);
    let left = |of: &Book, id: i64| of.person(id).map_or(0, |s| Balance::of(of, s, today).left());
    // Whose days left would change, one on a line.
    let moved = |after: &Book| {
        let changes = accrual::changes(&b, after, today);
        named(changes.iter().map(|x| format!("{}: {} → {}", s(x, "name"), x["before"], x["after"])).collect())
    };
    match act.name {
        "replace_records" => {
            let mut found: Vec<(Option<Rec>, Rec)> = vec![];
            for (n, v) in a_list(args, "records")?.iter().enumerate() {
                let wrong = |why: String| tell(format!("`records[{n}]`: {why}. Nothing was changed."));
                known_fields(v, &FIELDS, "a record").map_err(|e| wrong(e.1))?;
                let who = person(&b, &v["staff"]).map_err(|e| wrong(e.1))?;
                let (on, g) = read_record(v, now).map_err(|bad| wrong(reasons(&bad)))?;
                let was = record::get(c, who.id, on)?;
                let left_out = |k: &str| v.get(k).is_none();
                let old = was.clone().unwrap_or(Rec { staff: who.id, day: on, came: None, went: None, rest: None, note: String::new(), sample: false });
                let after = Rec {
                    came: if left_out("came") { old.came } else { g.came },
                    went: if left_out("went") { old.went } else { g.went },
                    rest: if left_out("rest") { old.rest } else { g.rest },
                    note: if left_out("note") { old.note.clone() } else { g.note.clone() },
                    ..old
                };
                let after = record::settle(after, g.same_day).map_err(|bad| wrong(reasons(&bad)))?;
                if found.iter().any(|(_, x)| (x.staff, x.day) == (after.staff, after.day)) {
                    return Err(wrong("the same person and day is there twice".into()));
                }
                found.push((was, after));
            }
            found.retain(|(was, after)| was.as_ref() != Some(after));
            if found.is_empty() {
                return Err(tell("Every record is already as asked. Nothing was changed."));
            }
            let line = |(was, after): &(Option<Rec>, Rec)| format!("{} {}: {} → {}", b.name(after.staff), day::write(after.day), was.as_ref().map_or_else(|| say("common.none"), &times), times(after));
            let rows = vec![(say("card.count"), found.len().to_string()), (say("card.which"), named(found.iter().map(line).collect()))];
            let stamp = stamp(&(&found, found.iter().map(|x| kept.name(x.1.staff)).collect::<Vec<_>>()));
            let work: Work = Box::new(move |c| {
                for (_, r) in &found {
                    record::put(c, r)?;
                }
                done(format!("{} changed.", count(found.len(), "record")), json!({ "records": found.iter().map(|(was, r)| json!({ "before": was.as_ref().map(Rec::json), "after": r.json() })).collect::<Vec<_>>() }))
            });
            Ok(Plan { title: say("card.replace_records"), rows, stamp, work })
        }
        "delete_record" => {
            let who = person(&b, &args["staff"])?;
            let on = a_day(args, "day")?.ok_or_else(|| tell("`day` is needed"))?;
            let r = record::get(c, who.id, on)?.ok_or_else(|| tell(format!("{} has no record on {}. Nothing was removed.", who.name, day::write(on))))?;
            let rows = vec![(say("card.staff"), who.name.clone()), (say("card.which"), format!("{} {}", day::write(on), times(&r)))];
            let stamp = stamp(&(&r, &who.name));
            let work: Work = Box::new(move |c| {
                record::delete(c, r.staff, r.day)?;
                done("Record removed.", json!({ "removed": r.json() }))
            });
            Ok(Plan { title: say("card.delete_record"), rows, stamp, work })
        }
        "decide_leave" => {
            let to = args["decision"].as_str().and_then(Stage::read).filter(|x| *x != Stage::Pending).ok_or_else(|| tell("`decision` must be approved, rejected or cancelled"))?;
            let ids: Vec<i64> = a_list(args, "ids")?.iter().map(|v| v.as_i64().ok_or_else(|| tell("`ids` must hold ids of requests"))).collect::<Out<_>>()?;
            let mut after = b.clone();
            let (found, failed) = leave::decide(&mut after, &ids, to);
            let failed: Vec<Value> = failed.iter().map(|f| json!({ "id": f.id, "name": f.name, "from": f.from.map(day::write), "why": reason(f.say["key"].as_str().unwrap_or_default(), &f.say["vars"]) })).collect();
            if found.is_empty() {
                return Err(tell(format!("None of them can be {}: {}", to.name(), failed.iter().map(|f| format!("{} {}", f["id"], s(f, "why"))).collect::<Vec<_>>().join("; "))));
            }
            let line = |l: &Leave| {
                let until = if l.last > l.first { format!(" – {}", day::write(l.last)) } else { String::new() };
                format!("{}: {} {}{until}", b.name(l.staff), kind_name(texts, lang, l), day::write(l.first))
            };
            let mut rows = vec![(say("card.count"), found.len().to_string()), (say("card.which"), named(found.iter().map(line).collect()))];
            let mut who: Vec<i64> = found.iter().map(|l| l.staff).collect();
            who.sort_unstable();
            who.dedup();
            let lefts: Vec<(i64, i64, i64)> = who.iter().map(|id| (*id, left(&b, *id), left(&after, *id))).filter(|x| x.1 != x.2).collect();
            if !lefts.is_empty() {
                rows.push((say("card.balance"), named(lefts.iter().map(|(id, x, y)| format!("{}: {} → {}", b.name(*id), number(*x), number(*y))).collect())));
            }
            let why = s(args, "why");
            let stamp = stamp(&(&found, found.iter().map(|l| b.cost(l)).collect::<Vec<_>>(), &lefts, found.iter().map(|l| b.name(l.staff)).collect::<Vec<_>>()));
            let work: Work = Box::new(move |c| {
                leave::keep_decision(c, &found, to, &why)?;
                let lefts: Vec<Value> = lefts.iter().map(|(id, x, y)| json!({ "staff": id, "before": number(*x), "after": number(*y) })).collect();
                let said = if failed.is_empty() { String::new() } else { format!(" {} left as they are.", failed.len()) };
                done(format!("{} {}.{said}", count(found.len(), "leave"), to.name()), json!({ "done": found.iter().map(|l| l.id).collect::<Vec<_>>(), "failed": failed, "days_left_today": lefts }))
            });
            let title = match to {
                Stage::Approved => "card.approve",
                Stage::Rejected => "card.reject",
                _ => "card.cancel",
            };
            Ok(Plan { title: say(title), rows, stamp, work })
        }
        "delete_adjustment" => {
            let id = args["id"].as_i64().unwrap_or(0);
            let a = b.adjustments.iter().find(|a| a.id == id).ok_or_else(|| tell(format!("There is no correction {id}. Find it with attendance_leave_balance.")))?;
            let mut after = b.clone();
            after.adjustments.retain(|x| x.id != id);
            let sign = say(if a.add { "adjust.sign_add" } else { "adjust.sign_used" });
            let note = if a.note.is_empty() { String::new() } else { format!(", {}", a.note) };
            let mut rows = vec![(say("card.staff"), b.name(a.staff).to_string()), (say("card.which"), format!("{} {sign} {}{note}", day::write(a.day), number(a.days)))];
            let moves = moved(&after);
            if !moves.is_empty() {
                rows.push((say("card.balance"), moves));
            }
            let stamp = stamp(&(a, b.name(a.staff), left(&b, a.staff), left(&after, a.staff)));
            let work: Work = Box::new(move |c| done("Correction removed.", setup::delete_adjustment(c, id)?));
            Ok(Plan { title: say("card.delete_adjustment"), rows, stamp, work })
        }
        "delete_staff" => {
            let who = person(&b, &args["staff"])?;
            let holds = staff::holds(c, who.id)?;
            let rows = vec![(say("card.staff"), who.name.clone()), (say("card.records"), holds.0.to_string()), (say("card.leaves"), holds.1.to_string()), (say("card.adjustments"), holds.2.to_string())];
            let (id, stamp) = (who.id, stamp(&(who, holds)));
            let work: Work = Box::new(move |c| {
                staff::delete(c, id)?;
                done("Person removed.", json!({ "removed": id, "records": holds.0, "leaves": holds.1, "adjustments": holds.2 }))
            });
            Ok(Plan { title: say("card.delete_staff"), rows, stamp, work })
        }
        "set_settings" => {
            for (k, of) in [("basis", &["joined", "fiscal", "none"][..]), ("round", &["exact", "half"][..])] {
                if given(args, k).is_some_and(|v| !of.contains(&v.as_str().unwrap_or_default())) {
                    return Err(tell(format!("`{k}` must be one of: {}", of.join(", "))));
                }
            }
            let rules = setup::read_rules(&b.rules, args).map_err(|bad| tell(format!("{}. Nothing was changed.", reasons(&bad))))?;
            if rules == b.rules {
                return Err(tell("The rules are already so. Give at least one that changes: basis, round, grace, auto_rest, week_limit."));
            }
            let (old, new) = (b.rules.json(), rules.json());
            let shown = |k: &str, v: &Value| match v {
                Value::Bool(on) => say(if *on { "card.on" } else { "card.off" }),
                Value::String(x) => say(&format!("rules.{k}_{x}")),
                other => other.to_string(),
            };
            let changed = ["basis", "round", "grace", "auto_rest", "week_limit"].into_iter().filter(|k| old[*k] != new[*k]);
            let mut rows: Vec<(String, String)> = changed.map(|k| (say(&format!("rules.{k}")), format!("{} → {}", shown(k, &old[k]), shown(k, &new[k])))).collect();
            let after = Book { rules: rules.clone(), ..b.clone() };
            let moves = accrual::changes(&b, &after, today);
            if !moves.is_empty() {
                rows.push((say("card.balance"), moved(&after)));
            }
            let stamp = stamp(&(&b.rules, &rules, json!(moves).to_string()));
            let work: Work = Box::new(move |c| {
                setup::put_rules(c, &rules)?;
                done("Rules changed.", json!({ "settings": rules.json(), "days_left_changed": moves }))
            });
            Ok(Plan { title: say("card.set_settings"), rows, stamp, work })
        }
        _ => {
            if !sample::there(c)? {
                return Err(tell("There is no sample to remove."));
            }
            let n = sample::count(c)?;
            let rows = vec![(say("card.staff"), n.0.to_string()), (say("card.records"), n.1.to_string()), (say("card.leaves"), n.2.to_string())];
            let work: Work = Box::new(|c| {
                sample::clear(c)?;
                done("Sample removed.", json!({ "removed": true }))
            });
            Ok(Plan { title: say("card.clear_sample"), rows, stamp: stamp(&n), work })
        }
    }
}

fn edit(app: &App, args: &Value, stamp: Option<&Value>, outside: bool, now: NaiveDateTime) -> Rpc {
    let act = act_of(args)?;
    if !act.asks {
        return app.write(|c| change(app, act, c, args, now));
    }
    if outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let e = app.env();
    app.write(|c| {
        let plan = plan(act, c, args, &e.texts, &e.lang, now)?;
        match stamp {
            Some(stamp) if *stamp == json!(plan.stamp) => {
                if act.name == "clear_sample" {
                    review::forget(app);
                }
                (plan.work)(c)
            }
            Some(_) => Err(tell("What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card.")),
            None => Err(tell("This needs the user's approval on a card in the app. Nothing was done.")),
        }
    })
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let now = app.now();
    match name {
        MONTH => month(app, args, now),
        RECORDS => records(app, args, now),
        BALANCE => balance(app, args, now),
        ACCRUAL => accrue(app, args, now),
        REQUESTS => requests(app, args),
        SETUP => setup_of(app, args, now),
        FROM_HR => from_hr(app, args, now),
        MONTH_WORK => month_work(app, args, now),
        TIDY if !outside => tidy(app, args, now),
        EDIT => edit(app, args, stamp, outside, now),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
    .map_err(in_english)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let act = act_of(args)?;
    if !act.asks {
        return Ok(json!({ "title": "", "rows": [], "stamp": "" }));
    }
    let plan = plan(act, &app.db()?, args, &app.env().texts, lang, app.now()).map_err(in_english)?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
