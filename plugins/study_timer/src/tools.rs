//! What an assistant can do here: the same data, sums and checks as the screen. What cannot be taken back shows a card first. The
//! card is made again when the work runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::clock::{self, Ctx, MINUTE};
use crate::entries::{self, Entry};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, ids, s, user, wrong};
use crate::stats::{self, PERIODS, Period};
use crate::subjects::{self, Subject, same};
use crate::{draft, review, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const STATUS: &str = "study_timer_status";
const CONTROL: &str = "study_timer_control";
const ENTRIES: &str = "study_timer_entries";
const EDIT_ENTRY: &str = "edit_study_timer_entry";
const STATS: &str = "study_timer_stats";
const SUBJECTS: &str = "study_timer_subjects";
const EDIT_SUBJECT: &str = "edit_study_timer_subject";
const READ_TEXT: &str = "study_timer_read_text";
const DRAFT: &str = "study_timer_draft";
const EDIT_DRAFT: &str = "edit_study_timer_draft";
const REVIEW: &str = "study_timer_review";
const EDIT_REVIEW: &str = "edit_study_timer_review";
const SAMPLES: &str = "study_timer_samples";

/// Entries of one change.
const MOST: usize = 50;
const LISTED: i64 = 100;
/// Entries named on a card.
const NAMED: usize = 10;
const COLORS: [&str; 8] = ["blue", "coral", "green", "amber", "magenta", "teal", "rose", "slate"];

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, covers: &'static [&'static str], does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false, covers }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

struct Tool {
    name: &'static str,
    about: &'static str,
    /// The methods of the screen it does the work of. With actions, each names its own.
    covers: &'static [&'static str],
    /// Without actions, what it may take.
    may: &'static [&'static str],
    acts: &'static [Act],
}

const TOOLS: [Tool; 13] = [
    Tool { name: STATUS, covers: &["state"], may: &[], acts: &[], about: "What the study timer measures right now (subject, memo, start, time so far, `long` when over 4 hours) and the totals of today and this week, with the running time in them. Call it when the user asks whether the timer runs or how much they studied today." },
    Tool { name: CONTROL, covers: &[], may: &[], about: "Starts, stops and corrects the running study timer. Call it when the user says that they start, stop or go on studying now. Only one runs at a time.", acts: &[
        act("start", &["timer.start"], "Starts to measure. A timer of another subject is stopped and recorded first, and given in `stopped`. The subject that already runs just runs on.", &[], &["subject", "memo"]),
        act("stop", &["timer.stop"], "Stops and records the time. After more than 24 hours it needs `end`.", &[], &["end"]),
        act("continue", &["timer.continue"], "Starts a new entry with the subject and memo of an earlier one.", &["id"], &[]),
        act("update", &["timer.update"], "Changes the subject, the memo or the start of what runs.", &[], &["subject", "memo", "date", "from"]),
        act("keep", &["timer.keep"], "Notes that the user still studies, when the timer has run for over 4 hours.", &[], &[]),
        asks(act("discard", &["timer.discard"], "Ends the running timer without recording it.", &[], &[])),
    ] },
    Tool { name: ENTRIES, covers: &["entries.list"], may: &["from", "to", "subject", "text", "limit"], acts: &[], about: "Lists recorded study entries, the newest first, with the number and the sum of all that fit. Call it to find the `id` of an entry or to tell what was studied. What runs now is not in it." },
    Tool { name: EDIT_ENTRY, covers: &[], may: &[], about: "Adds, corrects and removes recorded study entries. Call it for study whose day and times are clear; when a text holds several sessions or vague times, call study_timer_read_text instead.", acts: &[
        act("create", &["entry.save"], "Adds 1 to 50 entries. Each needs `date`, `from`, and `to` or `minutes`. `overlap` tells the time shared with other entries.", &["entries"], &[]),
        act("update", &["entry.save"], "Changes the given fields of 1 to 50 entries, each with its `id`. A new `from` moves the end along; a new `to` changes the length.", &["entries"], &[]),
        asks(act("delete", &["entries.delete"], "Removes 1 to 50 entries for good.", &["ids"], &[])),
    ] },
    Tool { name: STATS, covers: &["stats"], may: &["period", "offset", "from", "to", "subjects"], acts: &[], about: "Study time of a period: total, average a day, days studied, time by day, and by subject with percents and weekly goals, and in `next` what to study next. Call it for questions such as how much this week or what to do next, and tell its numbers as they are instead of adding up." },
    Tool { name: SUBJECTS, covers: &["state"], may: &[], acts: &[], about: "Lists the subjects with color, weekly goal, time of the last 7 days and number of entries, archived ones included. Call it to find the `id` or the exact name of a subject." },
    Tool { name: EDIT_SUBJECT, covers: &[], may: &[], about: "Adds, changes, archives and removes subjects. Call it when the user wants another subject, name, color or weekly goal.", acts: &[
        act("create", &["subject.save"], "Adds a subject.", &["name"], &["color", "goal_minutes"]),
        act("update", &["subject.save"], "Changes the given fields of a subject.", &["subject"], &["name", "color", "goal_minutes"]),
        act("archive", &["subject.archive"], "Hides a subject where one is chosen. Its entries stay.", &["subject"], &[]),
        act("restore", &["subject.archive"], "Brings an archived subject back.", &["subject"], &[]),
        asks(act("delete", &["subject.delete"], "Removes a subject for good. Its entries stay without a subject unless `with_entries` is true.", &["subject"], &["with_entries"])),
    ] },
    Tool { name: READ_TEXT, covers: &["draft.read", "draft.stop"], may: &["text", "replace", "stop"], acts: &[], about: "Starts to turn a text about past study into a draft of entries and returns at once. Look at the result with study_timer_draft a few seconds later. Nothing is recorded until the user agrees and `apply` of edit_study_timer_draft is called." },
    Tool { name: DRAFT, covers: &["state"], may: &[], acts: &[], about: "The draft read from a text: the text, its state, the entries found, what to check and why, overlaps, and what is in the way. Call it after study_timer_read_text, again while `state` is `reading`, and show the user the entries and every `check` before adding them." },
    Tool { name: EDIT_DRAFT, covers: &[], may: &[], about: "Corrects, adds or drops the draft of study_timer_draft.", acts: &[
        act("update", &["draft.update"], "Changes the given fields of one row.", &["row"], &["include", "date", "from", "to", "minutes", "subject", "memo"]),
        act("text", &["draft.text"], "Keeps `text` as what is written there, without reading it. \"\" empties it. The rows stay.", &["text"], &[]),
        act("apply", &["draft.apply"], "Records the included rows as entries and makes their new subjects. Only when the user has seen the draft and said to add it.", &[], &[]),
        act("discard", &["draft.discard"], "Drops the rows without recording them. The text stays.", &[], &[]),
    ] },
    Tool { name: REVIEW, covers: &[], may: &["period", "offset", "from", "to"], acts: &[], about: "The written look back at the study of a period: one line, what was done by subject, and what to do next. Call it when the user wants to look back or sum up what they studied. When its `state` is `none`, start it with edit_study_timer_review and call this again." },
    Tool { name: EDIT_REVIEW, covers: &[], may: &[], about: "Has the look back of study_timer_review written.", acts: &[
        act("write", &["review.write"], "Starts to write it, for up to 31 days, and returns at once. It takes the place of the one before for the same period. study_timer_review gives it some seconds later.", &[], &["period", "offset", "from", "to"]),
        act("stop", &["review.stop"], "Stops the writing.", &[], &[]),
    ] },
    Tool { name: SAMPLES, covers: &[], may: &[], about: "Made-up study data to look around with. Call it when the user wants to try the study timer with an example, or to be rid of the example.", acts: &[
        act("add", &["sample.add"], "Fills in 4 subjects and two weeks of entries when nothing is there yet, and gives a text to try study_timer_read_text with.", &[], &[]),
        asks(act("remove", &["sample.remove"], "Removes the made-up entries, the reviews, and the made-up subjects that the user recorded nothing in. Everything the user recorded and the running timer stay, also in a made-up subject, which then stays too.", &[], &[])),
    ] },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

/// The meaning of one argument of a tool.
fn prop(tool: &str, name: &str) -> Value {
    let subject = |more: &str| json!({ "type": ["integer", "string", "null"], "description": format!("Id or name of a subject.{more}") });
    let days = tool == ENTRIES || tool == STATS || tool == REVIEW || tool == EDIT_REVIEW;
    match name {
        "subject" if tool == ENTRIES => subject(" 0 for entries without one."),
        "subject" if tool == EDIT_DRAFT => subject(" A new name becomes a subject when the draft is added. \"\" for none."),
        "subject" if tool == EDIT_SUBJECT => subject(""),
        "subject" => subject(" null for none."),
        "subjects" => json!({ "type": "array", "items": { "type": ["integer", "string"] }, "description": "Only these subjects, by id or name. 0 is study without a subject." }),
        "memo" => text("What was studied, in a few words. At most 200 characters."),
        "id" => json!({ "type": "integer", "description": "Of an entry, from study_timer_entries." }),
        "ids" => json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of entries, from study_timer_entries." }),
        "entries" => {
            let fields = ["id", "subject", "date", "from", "to", "minutes", "memo"].map(|k| (k.to_string(), prop(tool, k)));
            json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(Value::Object(Map::from_iter(fields)), &[]), "description": "`id` only for `update`." })
        }
        "end" => text("When it really ended: HH:MM, or YYYY-MM-DD HH:MM. Without a day, the first such time after the start. Default now."),
        "from" if days => text("First day, YYYY-MM-DD."),
        "to" if days => text("Last day, YYYY-MM-DD."),
        "date" => text("Day of the start, YYYY-MM-DD."),
        "from" => text("Start, HH:MM of a 24-hour clock."),
        "to" => text("End, HH:MM of a 24-hour clock. Earlier than `from` means the next day."),
        "minutes" => json!({ "type": "integer", "minimum": 1, "maximum": 1440, "description": "Length, in place of `to`." }),
        "text" if tool == READ_TEXT => text("What the user wrote about their study, in their own words. At most 2000 characters."),
        "text" if tool == EDIT_DRAFT => text("What the user wrote about their study. At most 2000 characters."),
        "text" => text("Words in the memo."),
        "limit" => json!({ "type": "integer", "minimum": 1, "maximum": LISTED, "description": "Default 30." }),
        "period" => json!({ "type": "string", "enum": PERIODS, "description": "Default last7, or custom when `from` and `to` are given." }),
        "offset" => json!({ "type": "integer", "maximum": 0, "description": "-1 for the period before, and so on. Default 0." }),
        "name" => text("At most 40 characters."),
        "color" => json!({ "type": "string", "enum": COLORS, "description": "Default: the least used one." }),
        "goal_minutes" => json!({ "type": ["integer", "null"], "minimum": 1, "maximum": 6000, "description": "Goal for a week. null for none." }),
        "with_entries" => flag("Removes its entries too. Default false."),
        "replace" => flag("Drops a draft that was not added yet. Only when the user agrees."),
        "stop" => flag("Stops the reading instead."),
        "row" => json!({ "type": "integer", "minimum": 0, "description": "From study_timer_draft." }),
        _ => flag("Whether the row is recorded by `apply`."),
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = TOOLS.iter().map(|t| tool_json(t, outside)).collect();
    if outside {
        // Only the app reads it.
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    all
}

/// The methods a person allows each time the assistant presses for them on the screen: the work of every action with a card.
pub fn asking() -> Vec<&'static str> {
    TOOLS.iter().flat_map(|t| t.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect()
}

/// The methods without a tool, and why.
pub fn left_out() -> Value {
    json!({
        "rev": "Only a number the screen asks for every two seconds, to see whether something changed.",
        "entry.defaults": "Proposes the hours an empty form begins with. A tool gets its hours from what the user said.",
        "entry.check": "Works out the other boxes of the form while a person types. edit_study_timer_entry does the same with each entry and tells what overlaps.",
        "entries.restore": "The undo right after the click, with what that click removed. An assistant asks on a card before it removes something.",
        "draft.undo": "The undo right after the click that added the rows. edit_study_timer_entry removes entries, and edit_study_timer_subject subjects.",
    })
}

/// Every table, and the tools that read and change it.
pub fn data() -> Value {
    json!({
        "subjects": { "reads": [SUBJECTS], "changes": [EDIT_SUBJECT, EDIT_DRAFT, SAMPLES] },
        "entries": { "reads": [ENTRIES, STATUS, STATS], "changes": [EDIT_ENTRY, CONTROL, EDIT_DRAFT, EDIT_SUBJECT, SAMPLES] },
        "reviews": { "reads": [REVIEW], "changes": [EDIT_REVIEW, SAMPLES] },
        "settings": { "reads": [DRAFT], "changes": [READ_TEXT, EDIT_DRAFT], "why": "Holds the draft. Beside it are only the language and settings the person chose in the app, a count of changes, and what an undo needs." },
    })
}

fn tool_json(t: &Tool, outside: bool) -> Value {
    let acts: Vec<&Act> = t.acts.iter().filter(|a| !outside || !a.asks).collect();
    let takes = t.may.iter().chain(acts.iter().flat_map(|a| a.needs.iter().chain(a.may)));
    let mut props = Map::from_iter(takes.map(|k| (k.to_string(), prop(t.name, k))));
    let reads = t.acts.is_empty() && t.name != READ_TEXT;
    if acts.is_empty() {
        return json!({ "name": t.name, "description": t.about, "inputSchema": schema(Value::Object(props), &[]), "annotations": { "readOnlyHint": reads }, "covers": t.covers });
    }
    props.insert("action".into(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }));
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
        format!("\n- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let covers: Vec<&str> = acts.iter().flat_map(|a| a.covers).copied().collect();
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut v = json!({ "name": t.name, "description": format!("{}{}", t.about, acts.iter().map(line).collect::<String>()),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
    if !asking.is_empty() {
        v["ask"] = json!(asking);
    }
    v
}

/// A number in the place of a text would be read as an empty one, over what is there.
fn texts(tool: &str, args: &Value) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(k, v)| !v.is_null() && !v.is_string() && prop(tool, k)["type"] == "string") {
        Some((k, v)) => Err(tell(format!("`{k}` must be text, not {v}."))),
        None => Ok(()),
    }
}

/// The tool and the action a call names, once its arguments fit them.
fn named(name: &str, args: &Value) -> Out<(&'static Tool, Option<&'static Act>)> {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let act = if tool.acts.is_empty() {
        None
    } else {
        let names: Vec<&str> = tool.acts.iter().map(|a| a.name).collect();
        Some(tool.acts.iter().find(|a| args["action"] == a.name).ok_or_else(|| tell(format!("`action` must be one of: {}", names.join(", "))))?)
    };
    let (needs, may) = act.map_or((&[][..], tool.may), |a| (a.needs, a.may));
    let takes: Vec<&str> = needs.iter().chain(may).copied().collect();
    if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| !takes.contains(&k.as_str()) && (act.is_none() || *k != "action")) {
        return Err(tell(format!("`{k}` does not belong here. This takes: {}", if takes.is_empty() { "nothing".into() } else { takes.join(", ") })));
    }
    texts(tool.name, args)?;
    match needs.iter().find(|k| args[**k].is_null()) {
        Some(k) => Err(tell(format!("`{}` needs `{k}`", act.map_or(name, |a| a.name)))),
        None => Ok((tool, act)),
    }
}

/// The keys of the screen in words for an assistant.
fn english(key: &str) -> Option<&'static str> {
    Some(match key {
        "bad.future" | "bad.start_future" => "must not be later than now",
        "bad.zero" => "must be after the start",
        "bad.too_long" => "must be at most 24 hours after the start",
        "bad.length" | "bad.no_length" => "must be 1 to 1440, or give `to`",
        "bad.date" => "must be a real day as YYYY-MM-DD",
        "bad.time" => "must be a time as HH:MM",
        "bad.start_far" => "must be within the last 24 hours",
        "bad.name" => "must not be empty",
        "bad.name_long" => "must have at most 40 characters",
        "bad.name_taken" => "is the name of another subject already: see study_timer_subjects",
        "bad.goal" => "must be 1 to 6000, or null for no goal",
        "bad.range" => "must not be after `to`",
        "bad.range_long" => "must be at most a year after `from`",
        "error.nothing" => "`text` is empty: give the words of the user.",
        "error.too_long" => "`text` is longer than 2000 characters: give it in parts.",
        "error.nothing_checked" => "No row of the draft can be added: look at study_timer_draft and correct or include rows first.",
        "error.busy" => "The one before is still being worked on: wait, or stop it first.",
        "error.not_running" => "The timer is not running: start it with `start` of study_timer_control.",
        "error.need_end" => "The timer has run for more than 24 hours: ask the user when they stopped and call `stop` of study_timer_control with `end` first.",
        "error.gone" => "There is no such entry, subject or row: take it from study_timer_entries, study_timer_subjects or study_timer_draft.",
        "error.review_empty" => "There are no entries in this period: choose another one with study_timer_stats.",
        "error.review_long" => "A review covers at most 31 days: choose a shorter period.",
        "error.storage" => "The data could not be read or saved on this computer: try again.",
        "error.failed" => "It did not work: try again.",
        _ => return None,
    })
}

/// A result of the screen's own function. Boxes that do not hold become one sentence with the names an assistant knows.
fn held(v: Value, name: impl Fn(&str) -> &str) -> Rpc {
    let bad = |w: &Value| {
        let field = w["field"].as_str().unwrap_or_default();
        let key = if field == "length" { "bad.length" } else { w["key"].as_str().unwrap_or_default() };
        format!("`{}` {}", name(field), english(key).unwrap_or("is not right"))
    };
    match v["wrong"].as_array().filter(|w| !w.is_empty()) {
        Some(wrong) => Err(tell(format!("{}.", wrong.iter().map(bad).collect::<Vec<_>>().join("; ")))),
        None => Ok(v),
    }
}

/// A whole number, or nothing when none is given. 45.0 is one.
fn whole(v: &Value, name: &str) -> Out<Option<i64>> {
    let read = v.as_i64().or_else(|| v.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e9).map(|n| n as i64));
    if v.is_null() || read.is_some() { Ok(read) } else { Err(tell(format!("`{name}` must be a whole number, not {v}."))) }
}

fn entry_field(field: &str) -> &str {
    if field == "length" { "minutes" } else { field }
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// Reads and works in one transaction.
struct Desk<'a> {
    c: &'a Connection,
    ctx: &'a Ctx,
}

impl Desk<'_> {
    fn subjects(&self) -> Out<Vec<Subject>> {
        subjects::list(self.c, self.ctx)
    }

    /// A subject by id or name. Nothing when none is named.
    fn find(&self, v: &Value) -> Out<Option<Subject>> {
        let name = v.as_str().unwrap_or_default().trim();
        if v.is_null() || (v.is_string() && name.is_empty()) {
            return Ok(None);
        }
        let all = self.subjects()?;
        let id = v.as_i64().or_else(|| name.parse().ok());
        let found = all.iter().find(|x| same(&x.name) == same(name)).or_else(|| all.iter().find(|x| Some(x.id) == id));
        found.cloned().map(Some).ok_or_else(|| tell(format!("There is no subject {v}: see study_timer_subjects for ids and names.")))
    }

    fn must_find(&self, v: &Value) -> Out<Subject> {
        self.find(v)?.ok_or_else(|| tell("`subject` must be the id or name of a subject: see study_timer_subjects."))
    }

    /// The subject to record in.
    fn choose(&self, args: &Value) -> Out<Option<i64>> {
        match self.find(&args["subject"]) {
            Ok(Some(x)) if x.archived => Err(tell(format!("Subject {:?} is archived: bring it back with `restore` of edit_study_timer_subject when the user wants it.", x.name))),
            Ok(x) => Ok(x.map(|x| x.id)),
            Err(Fault(code, text)) => Err(Fault(code, format!("{text} Make it with `create` of edit_study_timer_subject when the user wants a new one."))),
        }
    }

    /// Ids for a filter; 0 stands for no subject.
    fn filter(&self, of: &[Value]) -> Out<Vec<i64>> {
        of.iter().map(|v| if *v == 0 { Ok(0) } else { Ok(self.must_find(v)?.id) }).collect()
    }

    fn time(&self, secs: &Value) -> Value {
        self.ctx.time(secs.as_i64().unwrap_or(0))
    }

    /// An entry of the screen as an assistant reads it.
    fn entry(&self, e: &Value) -> Value {
        let mut v = self.time(&e["secs"]);
        for (to, from) in [("id", "id"), ("subject", "name"), ("subject_id", "subject_id"), ("memo", "memo"), ("date", "date"), ("from", "from"), ("to", "to"), ("next_day", "next_day"), ("sample", "sample")] {
            v[to] = e[from].clone();
        }
        v
    }

    fn name<'v>(&self, e: &'v Value) -> &'v str {
        e["name"].as_str().or(e["subject"].as_str()).unwrap_or("no subject")
    }

    fn status(&self) -> Rpc {
        let state = stats::state(self.c, self.ctx, &json!({ "days": 0 }))?;
        let run = &state["running"];
        let sum = |k: &str, flag: &str| {
            let so_far = if run[flag] == true { run["secs"].as_i64() } else { None };
            self.ctx.time(state["sums"][k].as_i64().unwrap_or(0) + so_far.unwrap_or(0))
        };
        let mut shown = Value::Null;
        if !run.is_null() {
            shown = self.entry(run);
            shown["long"] = json!(run["ask_at"].as_i64().is_some_and(|at| self.ctx.now >= at));
            shown["over_24_hours"] = run["over_day"].clone();
        }
        let said = if run.is_null() { "The timer is not running.".into() } else { format!("Measuring {} for {}.", self.name(run), self.ctx.dur(run["secs"].as_i64().unwrap_or(0))) };
        done(said, json!({ "running": shown, "sample": state["sums"]["sample"], "today": sum("today", "in_today"), "week": sum("week", "in_week"), "week_from": state["week_from"], "now": format!("{} {}", state["today"].as_str().unwrap_or_default(), clock::hm(self.ctx.now)) }))
    }

    fn started(&self, v: &Value) -> Rpc {
        let stopped = if v["stopped"].is_null() { Value::Null } else { self.entry(&v["stopped"]) };
        let mut said = if v["same"] == true { format!("{} is already being measured. Nothing changed.", self.name(&v["entry"])) } else { format!("Started {}.", self.name(&v["entry"])) };
        if !stopped.is_null() {
            said = format!("Recorded {} of {}. {said}", stopped["time"].as_str().unwrap_or_default(), self.name(&stopped));
        }
        done(said, json!({ "running": self.entry(&v["entry"]), "stopped": stopped, "already_running": v["same"] }))
    }

    fn control(&self, act: &str, args: &Value) -> Rpc {
        let (c, ctx) = (self.c, self.ctx);
        match act {
            "start" => self.started(&entries::start(c, ctx, &json!({ "subject_id": self.choose(args)?, "memo": args["memo"] }))?),
            "continue" => self.started(&entries::go_on(c, ctx, args["id"].as_i64().unwrap_or(0))?),
            "stop" => {
                let end = s(args, "end").replace('T', " ");
                let (date, time) = end.split_once(' ').unwrap_or(("", &end));
                let v = held(entries::stop(c, ctx, &json!({ "date": date, "time": time }))?, |_| "end")?;
                let e = self.entry(&v["entry"]);
                done(format!("Stopped. Recorded {} of {}.", e["time"].as_str().unwrap_or_default(), self.name(&e)), json!({ "entry": e }))
            }
            "update" => {
                let mut set = json!({});
                if args.get("subject").is_some() {
                    set["subject_id"] = json!(self.choose(args)?);
                }
                for (to, from) in [("memo", "memo"), ("date", "date"), ("time", "from")] {
                    if !args[from].is_null() {
                        set[to] = args[from].clone();
                    }
                }
                let v = held(entries::update_running(c, ctx, &set)?, |f| if f == "time" { "from" } else { f })?;
                done("Changed what is being measured.", json!({ "running": self.entry(&v["entry"]) }))
            }
            "keep" => done("The timer goes on.", json!({ "running": self.entry(&entries::keep(c, ctx)?["entry"]) })),
            _ => {
                let was = entries::running(c)?.map(|e| self.entry(&e.json(ctx.now)));
                entries::discard(c, &Value::Null)?;
                done("The timer was ended and nothing was recorded.", json!({ "discarded": was }))
            }
        }
    }

    fn entries(&self, args: &Value) -> Rpc {
        for k in ["from", "to"] {
            if !args[k].is_null() && clock::read_day(&s(args, k)).is_none() {
                return Err(tell(format!("`{k}` must be a real day as YYYY-MM-DD.")));
            }
        }
        let subjects = if args["subject"].is_null() { vec![] } else { self.filter(&[args["subject"].clone()])? };
        let limit = args["limit"].as_i64().unwrap_or(30).clamp(1, LISTED);
        let v = entries::list(self.c, self.ctx, &json!({ "from": args["from"], "to": args["to"], "text": args["text"], "subjects": subjects, "limit": limit }))?;
        let some: Vec<Value> = v["entries"].as_array().into_iter().flatten().map(|e| self.entry(e)).collect();
        let total = self.time(&v["secs"]);
        done(format!("{} entries, {} in all.", v["count"], total["time"].as_str().unwrap_or_default()), json!({ "entries": some, "count": v["count"], "total": total }))
    }

    /// One entry of `create` or `update` in the boxes of the screen.
    fn form(&self, v: &Value, update: bool) -> Rpc {
        texts(EDIT_ENTRY, v)?;
        let given = |k: &str| !v[k].is_null();
        if given("to") && given("minutes") {
            return Err(tell("Give `to` or `minutes`, not both."));
        }
        if update != given("id") {
            return Err(tell(if update { "`update` needs the `id` of each entry, from study_timer_entries." } else { "`create` takes no `id`; `update` changes an entry." }));
        }
        let mut form = json!({ "subject_id": null, "memo": "", "secs": null });
        if let Some(id) = whole(&v["id"], "id")? {
            let e = entries::get(self.c, id)?.json(self.ctx.now);
            for k in ["id", "date", "from", "secs", "subject_id", "memo"] {
                form[k] = e[k].clone();
            }
        }
        for k in ["date", "from", "to", "memo"] {
            if given(k) {
                form[k] = v[k].clone();
            }
        }
        if let Some(n) = whole(&v["minutes"], "minutes")? {
            form["secs"] = json!(n.saturating_mul(MINUTE));
        }
        if v.get("subject").is_some() {
            form["subject_id"] = json!(self.choose(v)?);
        }
        if given("to") {
            form["secs"] = match entries::fit(self.ctx, &form, None, "to") {
                Ok((_, secs)) => json!(secs),
                Err(bad) => return held(wrong(&bad), entry_field),
            };
        }
        Ok(form)
    }

    fn save_entries(&self, args: &Value, update: bool) -> Rpc {
        let rows = args["entries"].as_array().filter(|a| (1..=MOST).contains(&a.len())).ok_or_else(|| tell(format!("`entries` must hold 1 to {MOST} entries.")))?;
        let mut saved = vec![];
        for (n, row) in rows.iter().enumerate() {
            let save = || held(entries::save(self.c, self.ctx, &self.form(row, update)?)?, entry_field);
            let v = save().map_err(|Fault(code, text)| Fault(code, format!("Entry {} of {}: {} No entry was saved.", n + 1, rows.len(), english(&text).unwrap_or(&text))))?;
            saved.push(v["entry"].clone());
        }
        let mut shown = vec![];
        for e in &saved {
            let span = (e["start"].as_i64().unwrap_or(0), e["end"].as_i64().unwrap_or(0));
            let mut v = self.entry(e);
            v["overlap"] = self.ctx.time(entries::overlap(self.c, self.ctx, span, e["id"].as_i64(), &[])?);
            shown.push(v);
        }
        done(format!("{} entries {}.", shown.len(), if update { "changed" } else { "added" }), json!({ "entries": shown }))
    }

    /// The entries that `delete` names, all of them there.
    fn chosen(&self, args: &Value) -> Out<Vec<Entry>> {
        let mut asked = ids(args, "ids");
        asked.sort_unstable();
        asked.dedup();
        if asked.is_empty() || asked.len() > MOST {
            return Err(tell(format!("`ids` must hold 1 to {MOST} ids from study_timer_entries.")));
        }
        let found = entries::find(self.c, &json!({ "ids": asked }))?;
        match asked.iter().find(|id| !found.iter().any(|e| e.id == **id)) {
            Some(id) => Err(tell(format!("There is no recorded entry {id}, so nothing was removed: see study_timer_entries."))),
            None => Ok(found),
        }
    }

    /// The period of a call in the words of the screen.
    fn period(&self, args: &Value) -> Rpc {
        let chosen = !args["from"].is_null() || !args["to"].is_null();
        let period = args["period"].as_str().unwrap_or(if chosen { "custom" } else { "last7" });
        if !PERIODS.contains(&period) {
            return Err(tell(format!("`period` must be one of: {}.", PERIODS.join(", "))));
        }
        Ok(json!({ "period": period, "offset": args["offset"], "from": args["from"], "to": args["to"] }))
    }

    fn next(&self, of: &Value) -> Value {
        let one = |n: &Value| json!({ "subject": n["name"], "subject_id": n["subject_id"], "what": n["what"], "minutes": n["minutes"], "why": n["why"] });
        of.as_array().into_iter().flatten().map(one).collect()
    }

    fn stats(&self, args: &Value) -> Rpc {
        let mut asked = self.period(args)?;
        asked["subjects"] = json!(self.filter(args["subjects"].as_array().map_or(&[], Vec::as_slice))?);
        let v = held(stats::stats(self.c, self.ctx, &asked)?, |f| f)?;
        let list = |k: &str| v[k].as_array().into_iter().flatten();
        let subject = |x: &Value| {
            let mut one = self.time(&x["secs"]);
            for (to, from) in [("subject", "name"), ("subject_id", "subject_id"), ("percent", "percent"), ("under_1_percent", "under_one"), ("archived", "archived")] {
                one[to] = x[from].clone();
            }
            let goal = &x["goal"];
            if !goal.is_null() {
                one["weekly_goal"] = json!({ "goal": self.ctx.time(goal["min"].as_i64().unwrap_or(0) * MINUTE), "percent": goal["percent"], "left": self.time(&goal["left"]), "done": goal["done"] });
            }
            one
        };
        let bar = |b: &Value| {
            let mut one = self.time(&b["secs"]);
            (one["from"], one["to"]) = (b["from"].clone(), b["to"].clone());
            one
        };
        let total = self.time(&v["total"]);
        done(
            format!("{} from {} to {}.", total["time"].as_str().unwrap_or_default(), v["from"].as_str().unwrap_or_default(), v["to"].as_str().unwrap_or_default()),
            json!({ "from": v["from"], "to": v["to"], "sample": v["sample"], "total": total, "average_a_day": self.time(&v["average"]), "days_studied": v["studied"], "days_counted": v["of"],
                "by_day": list("bars").map(bar).collect::<Vec<_>>(), "by_subject": list("subjects").map(subject).collect::<Vec<_>>(), "entries": list("entries").map(|e| self.entry(e)).collect::<Vec<_>>(),
                "running_not_counted": if v["running"].is_null() { Value::Null } else { self.time(&v["running"]) }, "next": self.next(&v["next"]) }),
        )
    }

    fn subject(&self, x: &Subject) -> Value {
        json!({ "id": x.id, "name": x.name, "color": COLORS.get(x.color as usize), "weekly_goal": x.goal_min.map(|m| self.ctx.time(m * MINUTE)), "archived": x.archived,
            "last_7_days": self.ctx.time(x.last7), "entries": x.entries, "running": x.running, "sample": x.sample })
    }

    fn edit_subject(&self, act: &str, args: &Value) -> Rpc {
        let mut set = json!({});
        for (to, from) in [("name", "name"), ("goal_min", "goal_minutes")] {
            if let Some(v) = args.get(from) {
                set[to] = v.clone();
            }
        }
        if let Some(name) = args["color"].as_str() {
            set["color"] = json!(COLORS.iter().position(|x| *x == name).ok_or_else(|| tell(format!("`color` must be one of: {}.", COLORS.join(", "))))?);
        }
        let of = if act == "create" { None } else { Some(self.must_find(&args["subject"])?) };
        let id = of.as_ref().map(|x| x.id);
        match (act, of) {
            ("delete", Some(x)) => {
                let with = args["with_entries"] == true;
                subjects::delete(self.c, self.ctx, x.id, with)?;
                done(format!("Subject {} removed. Its {} entries {}.", x.name, x.entries, if with { "were removed too" } else { "stay without a subject" }), json!({ "removed": x.name, "entries": x.entries, "entries_removed": with }))
            }
            ("archive" | "restore", Some(x)) => {
                subjects::archive(self.c, self.ctx, x.id, act == "archive")?;
                done(format!("Subject {} {act}d.", x.name), json!({ "subject": self.subject(&subjects::get(self.c, self.ctx, x.id)?) }))
            }
            _ => {
                if let Some(id) = id {
                    set["id"] = json!(id);
                }
                let v = held(subjects::save(self.c, self.ctx, &set)?, |f| if f == "goal" { "goal_minutes" } else { f })?;
                if !v["archived"].is_null() {
                    return Err(tell(format!("Subject {} has this name and is archived: bring it back with `restore`.", v["archived"]["name"])));
                }
                done("Subject saved.", json!({ "subject": self.subject(&subjects::get(self.c, self.ctx, v["subject"]["id"].as_i64().unwrap_or(0))?) }))
            }
        }
    }

    fn draft(&self, v: &Value) -> Rpc {
        let say = |key: &Value, vars: &Value| self.ctx.t(key.as_str().unwrap_or_default(), &[("time", self.ctx.dur(vars["secs"].as_i64().unwrap_or(0)))]);
        let row = |r: &Value| {
            let mut one = if r["secs"].is_null() { json!({ "minutes": null, "time": null }) } else { self.time(&r["secs"]) };
            for (to, from) in [("row", "row"), ("include", "on"), ("date", "date"), ("from", "from"), ("to", "to"), ("next_day", "next_day"), ("subject", "subject"), ("new_subject", "is_new"), ("restores_archived_subject", "restores"), ("memo", "memo"), ("quote", "quote"), ("already_there", "there")] {
                one[to] = r[from].clone();
            }
            one["check"] = r["checks"].as_array().into_iter().flatten().map(|x| json!({ "field": x["field"], "why": say(&x["key"], &x["vars"]) })).collect();
            one["overlap"] = self.time(&r["overlap"]);
            one["problem"] = if r["bad"].is_null() { Value::Null } else { json!(say(&r["bad"], &Value::Null)) };
            one
        };
        let rows: Vec<Value> = v["rows"].as_array().into_iter().flatten().map(row).collect();
        let total = self.time(&v["secs"]);
        let said = match v["state"].as_str().unwrap_or_default() {
            "reading" => "The text is still being read. Look again in a few seconds.".into(),
            "nothing" => "No study was found in the text.".into(),
            "failed" => "The text could not be read. Try again, or add entries with edit_study_timer_entry.".into(),
            "none" => "There is no draft. Start one with study_timer_read_text.".into(),
            _ => format!("{} rows, {} included, {}. Nothing is recorded yet.", rows.len(), v["on"], total["time"].as_str().unwrap_or_default()),
        };
        done(said, json!({ "state": v["state"], "text": v["text"], "read_without_ai": v["by"] == "rules", "left_out_not_in_text": v["dropped"], "included": v["on"], "total": total, "rows": rows }))
    }

    fn edit_draft(&self, act: &str, args: &Value) -> Rpc {
        match act {
            "apply" => {
                let v = draft::apply(self.c, self.ctx)?;
                let total = self.time(&v["secs"]);
                done(format!("{} entries recorded, {}.", v["n"], total["time"].as_str().unwrap_or_default()), json!({ "entries": v["n"], "total": total }))
            }
            "text" => {
                let text = args["text"].as_str().ok_or_else(|| tell("`text` must be the words of the user, or \"\" to empty it."))?;
                draft::rewrite(self.c, text)?;
                done("The text was kept. Nothing was read or recorded.", json!({}))
            }
            "discard" => {
                draft::discard(self.c)?;
                done("The draft was dropped.", json!({}))
            }
            _ => {
                let mut set = json!({ "on": args["include"], "date": args["date"], "from": args["from"], "to": args["to"], "memo": args["memo"] });
                if let Some(n) = whole(&args["minutes"], "minutes")? {
                    set["length"] = json!(n.to_string());
                }
                set["subject"] = match &args["subject"] {
                    v @ Value::Number(_) => json!(self.must_find(v)?.name),
                    v => v.clone(),
                };
                let v = draft::update(self.c, self.ctx, args["row"].as_u64(), &set)?;
                self.draft(&held(v, |f| if f == "on" { "include" } else { entry_field(f) })?["draft"])
            }
        }
    }

    fn review(&self, args: &Value) -> Rpc {
        let p = self.review_period(args)?;
        let v = review::kept(self.c, self.ctx, &p)?;
        let writing = review::writing(self.c)?;
        let (from, to) = (p.from.to_string(), p.to.to_string());
        let state = if writing == json!({ "from": from, "to": to }) { "writing" } else if v.is_null() { "none" } else { "ready" };
        let said = match state {
            "writing" => "The review is being written. Read it again in a few seconds.",
            "none" => "Nothing is written for this period yet. Start it with `write` of edit_study_timer_review.",
            _ if v["failed"] == true => "The last writing failed. `write` of edit_study_timer_review tries again.",
            _ => "What was written for the period.",
        };
        let did = |d: &Value| json!({ "subject": d["name"], "text": d["text"], "entries": d["entries"] });
        let sample = entries::between(self.c, p.from, p.to)?.iter().any(|e| e.sample);
        done(said, json!({ "state": state, "from": from, "to": to, "sample": sample, "line": v["line"], "did": v["did"].as_array().into_iter().flatten().map(did).collect::<Vec<_>>(), "next": self.next(&v["next"]),
            "written": format!("{} {}", s(&v, "at_day"), s(&v, "at_time")).trim(), "entries_changed_since": v["changed"], "failed": v["failed"] }))
    }

    fn review_period(&self, args: &Value) -> Out<Period> {
        Period::read(self.ctx, &self.period(args)?).map_err(|bad| held(wrong(&[bad]), |f| f).err().unwrap_or_else(|| tell("This period does not work.")))
    }

    fn work(&self, tool: &str, act: &str, args: &Value) -> Rpc {
        match tool {
            STATUS => self.status(),
            CONTROL => self.control(act, args),
            ENTRIES => self.entries(args),
            EDIT_ENTRY if act == "delete" => {
                let found = self.chosen(args)?;
                let gone: Vec<i64> = found.iter().map(|e| e.id).collect();
                entries::delete(self.c, &gone)?;
                done(format!("{} entries removed.", gone.len()), json!({ "removed": gone, "total": self.ctx.time(found.iter().map(|e| e.secs(self.ctx.now)).sum()) }))
            }
            EDIT_ENTRY => self.save_entries(args, act == "update"),
            STATS => self.stats(args),
            SUBJECTS => {
                let all: Vec<Value> = self.subjects()?.iter().map(|x| self.subject(x)).collect();
                done(format!("{} subjects.", all.len()), json!({ "subjects": all }))
            }
            EDIT_SUBJECT => self.edit_subject(act, args),
            DRAFT => self.draft(&draft::json(self.c, self.ctx)?),
            EDIT_DRAFT => self.edit_draft(act, args),
            EDIT_REVIEW => {
                review::stop(self.c)?;
                done("The writing was stopped.", json!({}))
            }
            REVIEW => self.review(args),
            SAMPLES if act == "add" => {
                let v = sample::add(self.c, self.ctx)?;
                done(if v["added"] == true { "Made-up subjects and entries were added." } else { "Nothing was added: there are subjects or entries already." }, v)
            }
            _ => {
                let v = sample::remove(self.c, self.ctx)?;
                // Counts what was removed: none of the person's own is.
                done("The made-up data was removed.", json!({ "subjects": v["subjects"], "entries": v["entries"], "own_entries": 0 }))
            }
        }
    }

    /// What the person reads before allowing an action, in the language of `ctx`.
    fn card(&self, tool: &str, args: &Value) -> Out<Card> {
        let ctx = self.ctx;
        let say = |key: &str| ctx.t(key, &[]);
        let name = |of: &Option<String>| of.clone().unwrap_or_else(|| say("common.no_subject"));
        match tool {
            CONTROL => {
                let e = entries::running(self.c)?.ok_or_else(|| user("error.not_running"))?;
                Ok(Card::new(say("card.discard"), vec![(say("card.subject"), name(&e.name)), (say("card.elapsed"), ctx.dur(e.secs(ctx.now)))], &e))
            }
            EDIT_ENTRY => {
                let found = self.chosen(args)?;
                let line = |e: &Entry| {
                    let range = ctx.t("common.range", &[("from", clock::hm(e.start)), ("to", clock::hm(e.start + e.secs(ctx.now)))]);
                    let parts = [format!("{} {range}", e.day()), name(&e.name), e.memo.clone(), ctx.dur(e.secs(ctx.now))];
                    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
                };
                let mut lines: Vec<String> = found.iter().take(NAMED).map(line).collect();
                if found.len() > NAMED {
                    lines.push(ctx.t("card.more", &[("n", (found.len() - NAMED).to_string())]));
                }
                let sum = found.iter().map(|e| e.secs(ctx.now)).sum();
                let rows = vec![(say("card.count"), found.len().to_string()), (say("card.sum"), ctx.dur(sum)), (say("card.which"), lines.join("\n"))];
                Ok(Card::new(say("card.delete_entries"), rows, &found))
            }
            EDIT_SUBJECT => {
                let x = self.must_find(&args["subject"])?;
                let with = args["with_entries"] == true;
                let mut rows = vec![(say("card.subject"), x.name.clone()), (say("card.count"), x.entries.to_string())];
                if x.entries > 0 {
                    rows.push((say("card.entries_kept"), say(if with { "card.gone" } else { "card.kept" })));
                }
                if x.running {
                    rows.push((say("card.running"), say(if with { "card.running_gone" } else { "card.running_kept" })));
                }
                Ok(Card::new(say("card.delete_subject"), rows, &(x.id, &x.name, x.entries, x.running, with)))
            }
            _ => {
                let n = sample::count(self.c)?;
                if n["subjects"] == 0 && n["entries"] == 0 {
                    return Err(tell("There is no made-up data to remove."));
                }
                let rows = [("card.subjects", "subjects"), ("card.count", "entries"), ("card.mine", "mine")].map(|(label, k)| (say(label), n[k].to_string()));
                Ok(Card::new(say("card.clear_sample"), rows.to_vec(), &n.to_string()))
            }
        }
    }
}

struct Card {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
}

impl Card {
    fn new(title: String, rows: Vec<(String, String)>, of: &impl Hash) -> Self {
        let mut h = DefaultHasher::new();
        of.hash(&mut h);
        Card { title, rows, stamp: format!("{:x}", h.finish()) }
    }
}

/// These two work on after the answer, so they cannot run inside the transaction of a call.
fn begin(app: &App, tool: &str, args: &Value) -> Rpc {
    if tool == EDIT_REVIEW {
        let (c, ctx) = (app.db()?, app.ctx());
        let p = Desk { c: &c, ctx: &ctx }.review_period(args)?;
        let span = json!({ "from": p.from.to_string(), "to": p.to.to_string() });
        app.write_review(&span)?;
        return done("The review is being written. Call study_timer_review for the same period in a few seconds.", json!({ "started": true, "from": span["from"], "to": span["to"] }));
    }
    if args["stop"] == true {
        app.write(draft::stop)?;
        return done("The reading was stopped.", json!({ "started": false }));
    }
    let v = app.read_text(args["text"].as_str().unwrap_or_default(), args["replace"] == true)?;
    match v["confirm"].as_u64() {
        Some(n) => done(format!("Nothing was read: a draft with {n} rows is waiting. Ask the user whether to drop it, then call again with `replace` true."), json!({ "started": false, "rows_waiting": n })),
        None => done("The text is being read. Call study_timer_draft in a few seconds.", json!({ "started": true })),
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (tool, act) = named(name, args)?;
    let asks = act.is_some_and(|a| a.asks);
    let act = act.map_or("", |a| a.name);
    if asks && outside {
        return Err(tell(format!("`{act}` works only in a conversation inside the app, where the user can approve it.")));
    }
    if tool.name == READ_TEXT || (tool.name == EDIT_REVIEW && act == "write") {
        return begin(app, tool.name, args);
    }
    let ctx = app.ctx();
    app.write(|c| {
        let desk = Desk { c, ctx: &ctx };
        if asks && given != Some(&json!(desk.card(tool.name, args)?.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        desk.work(tool.name, act, args)
    })
}

/// The screen's own faults are locale keys.
fn plain(Fault(code, text): Fault) -> Fault {
    Fault(code, english(&text).map_or(text, String::from))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(plain)
}

/// What the person reads before allowing a call. `lang` is the language they read.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let (tool, act) = named(name, args)?;
        if !act.is_some_and(|a| a.asks) {
            return Err(tell("This needs no approval."));
        }
        let c = app.db()?;
        let ctx = Ctx { lang: lang.into(), ..app.ctx() };
        let card = Desk { c: &c, ctx: &ctx }.card(tool.name, args)?;
        let rows: Vec<Value> = card.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": card.title, "rows": rows, "stamp": card.stamp }))
    };
    make().map_err(plain)
}
