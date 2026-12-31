//! What an assistant can do here: the same data and actions as the screen, with the same checks and counting. No tool asks a model.
//! What cannot be taken back shows a card first. The card and the work are one plan, made again when it runs: when what it would
//! touch is no longer what the card showed, nothing is done.
use crate::app::App;
use crate::calc::{Place, State};
use crate::day::{self, Ctx, shift};
use crate::habits::{self, Kept, Wrong};
use crate::model::{Action, EMOJI, Mark, SLOTS, UNITS, num};
use crate::records::{self, Act as Press};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::undo::Batch;
use crate::{db, review, sample, view};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const OVERVIEW: &str = "habits_overview";
pub const HISTORY: &str = "habits_history";
pub const REVIEW: &str = "habits_review";
pub const EDIT: &str = "habits_edit";
pub const EDIT_RECORD: &str = "habits_edit_record";
pub const SETTINGS: &str = "habits_settings";
pub const SAMPLE: &str = "habits_sample";
const MOST_RECORDS: usize = 30;
const MOST_ADDED: usize = 10;
const MOST_DELETED: usize = 20;
const MOST_LISTED: usize = 500;
const LONGEST: i64 = 366;
/// Lines of one kind on a card.
const NAMED: usize = 10;
const FIELDS: [&str; 12] = ["name", "emoji", "motto", "kind", "goal", "unit", "unit_name", "step", "freq", "start", "slot", "reminders"];

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &[], asks: false, covers }
}

const fn may(mut a: Act, may: &'static [&'static str]) -> Act {
    a.may = may;
    a
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

/// A tool that changes one kind of thing.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 4] = [
    Edit { name: EDIT, does: "Changes the user's habits. Look with habits_overview first.", acts: &[
        may(act("add", "Makes 1 to 10 habits and gives their ids. When one has the name of a habit that is there, none is made and `already_there` names it.", &["habits"], &["habit.save", "read.save"]), &["allow_duplicate"]),
        act("update", "Changes the given fields of one habit and gives them as they were. A new goal counts from today, a new frequency from this week. Only when the user agreed to it.", &["habit_id", "set"], &["habit.save", "review.apply"]),
        act("archive", "Puts a habit away. Its records stay and the days until it is restored are not counted.", &["habit_id"], &["habit.archive"]),
        act("restore", "Takes a habit back out of the archive.", &["habit_id"], &["habit.restore"]),
        asks(act("delete", "Removes 1 to 20 habits with all their records. For a break use `archive` instead.", &["habit_ids"], &["habit.delete"])),
    ] },
    Edit { name: EDIT_RECORD, does: "Changes what is written on the days of the habits.", acts: &[
        act("write", "Writes down what the user did or did not do: 1 to 30 lines, all of them or none. Find the habit with habits_overview first; when none fits, ask whether to make one, and once it is made write down the day the user told. Gives each day as it was and as it is now, and the streak.", &["records"], &["record", "day.save", "read.save"]),
        asks(act("clear", "Removes what is written on 1 to 30 days, notes too. For a day off `write` `skipped` instead.", &["days"], &[])),
    ] },
    Edit { name: SETTINGS, does: "The user's choices for the whole plugin. habits_overview tells what they are now.", acts: &[
        act("set_week_start", "Sets the day a week begins with. Every week is counted anew, past ones too.", &["week_start"], &["week_start"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up habits to look around with.", acts: &[
        act("load", "Fills in five made-up habits with five weeks of records. Refused when there are any habits.", &[], &["sample.load"]),
        asks(act("clear", "Removes the made-up habits and all that was written on them. The user's own stay.", &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 9] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("undo", "Takes the last change back right after the click on the screen. The answers of the tools hold the values from before."),
    ("read", "Has a model find records and habits in the text of the box. The assistant reads what the user says itself and calls habits_edit_record or habits_edit."),
    ("read.look", "Works out what the rows would do while the person corrects them, before anything is saved."),
    ("read.pick", "Puts a text no habit was found for on the habit the person picks, before it is saved."),
    ("text.keep", "Keeps what the person is writing in the box until they come back to it."),
    ("review.run", "Has a model put the look back on the screen into sentences. The assistant says it in its own words, from habits_review."),
    ("review.stop", "Stops that writing."),
    ("review.keep", "Folds a card of that look back on the screen when the person leaves the habit as it is. No habit changes by it."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 7] = [
    ("settings", &[OVERVIEW, REVIEW], &[SETTINGS], "It also holds what is the plugin's own: the language and model of the app, a counter of changes, the text being written in the box and the look back a model wrote for the screen."),
    ("habits", &[OVERVIEW], &[EDIT, SAMPLE], ""),
    ("freqs", &[OVERVIEW], &[EDIT, SAMPLE], ""),
    ("pauses", &[OVERVIEW], &[EDIT], ""),
    ("records", &[HISTORY, OVERVIEW, REVIEW], &[EDIT_RECORD, EDIT, SAMPLE], ""),
    ("undo", &[], &[], "Holds the values before the changes of the last day for the undo button of the screen. The answers of the tools hold the values from before."),
    ("told", &[], &[], "Notes which reminders of today were shown, so that none comes twice."),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn list_of(items: Value, most: usize) -> Value {
    json!({ "type": "array", "minItems": 1, "maxItems": most, "items": items })
}

fn fields() -> Value {
    json!({
        "name": text("At most 40 characters."),
        "emoji": one_of(&EMOJI, "Default ⭐."),
        "motto": text("At most 60 characters."),
        "kind": one_of(&["check", "amount"], "`check`: done or not. `amount`: an amount to reach each day. Default `amount` when there is a goal, else `check`. Fixed once there are records."),
        "goal": { "type": "number", "minimum": 0.01, "maximum": 100_000, "description": "Of one day, at most 2 decimals. Only for `amount`." },
        "unit": one_of(&UNITS, "Of the goal. Default times. `custom` needs `unit_name`. Fixed once there are records."),
        "unit_name": text("The word for a custom unit, at most 10 characters."),
        "step": { "type": "number", "description": "What one press adds, up to the goal. Default 1 for times and cups, else the goal." },
        "freq": { "type": "object", "description": "{\"type\":\"days\",\"days\":[0,2,4]} on weekdays, 0 is Monday and 6 is Sunday; {\"type\":\"weekly\",\"n\":3} 1 to 6 times a week on any days; {\"type\":\"interval\",\"n\":2} every 2 to 30 days. Default every day.",
            "properties": { "type": { "type": "string", "enum": ["days", "weekly", "interval"] }, "days": { "type": "array", "items": { "type": "integer", "minimum": 0, "maximum": 6 } }, "n": { "type": "integer" } },
            "required": ["type"], "additionalProperties": false },
        "start": text("YYYY-MM-DD, from 90 days ago to 365 days ahead. Default today."),
        "slot": one_of(&SLOTS, "Default any."),
        "reminders": { "type": "array", "items": { "type": "string" }, "maxItems": 4, "description": "Times as HH:MM, 24 hours. The app reminds only while it is open." },
    })
}

fn props() -> Value {
    let id = json!({ "type": "integer", "description": "Of a habit, from habits_overview." });
    let day = |about: &str| text(&format!("YYYY-MM-DD, from 90 days ago to today.{about}"));
    let record = json!({
        "habit_id": id, "date": day(" Default today."),
        "how": one_of(&["add", "total", "done", "missed", "skipped"], "`add`: this much more. `total`: this much in all that day. `done`: done, or filled up to the goal. `missed`: the user says they did not do it. `skipped`: a day off that is not counted and does not break the streak."),
        "amount": { "type": "number", "description": "In the unit of the habit, for `add` and `total`. `add` without it adds the `step` of the habit. Never make one up." },
        "note": text("Why it was missed or anything the user adds, at most 200 characters. Replaces the note of that day."),
    });
    json!({
        "habits": list_of(schema(fields(), &["name"]), MOST_ADDED),
        "allow_duplicate": { "type": "boolean", "description": "Makes them although the name is there. Only when the user says so." },
        "habit_id": id, "habit_ids": list_of(id.clone(), MOST_DELETED), "set": schema(fields(), &[]),
        "records": list_of(schema(record, &["habit_id", "how"]), MOST_RECORDS),
        "days": list_of(schema(json!({ "habit_id": id, "date": day("") }), &["habit_id", "date"]), MOST_RECORDS),
        "week_start": one_of(&["monday", "sunday"], "The first day of a week."),
    })
}

impl Edit {
    /// `None` when nothing is left that needs no card.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = props();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>());
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    /// The action a call names, once its arguments fit it.
    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some(k) = args.as_object().into_iter().flatten().map(|x| x.0).find(|k| *k != "action" && !takes.contains(&k.as_str())) {
            return Err(tell(if takes.is_empty() { format!("`{name}` does not take `{k}`") } else { format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", ")) }));
        }
        match act.needs.iter().find(|k| args[**k].is_null()) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

pub fn list(outside: bool) -> Vec<Value> {
    let look = |name: &str, covers: &[&str], about: &str, props: Value| {
        let mut tool = json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": schema(props, &[]) });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    };
    let week = "A week has `t` (planned), `d` (done), `l` (missed for good), `left`, `rate` (percent, null when there is nothing to count) and `days` (days really done). The week with `current` is only so far.";
    let looks = [
        look(OVERVIEW, &["state", "habit"], &format!("The user's habits: today's date, the settings of each habit, what is written on `day` and whether it is `todo` that day, `full` (the week's share is done) or `resting`, the streak now and at its best, this week and last week, all of them together, the day a week begins with, the archived ones with their settings, when a habit was put away (`away`, `to` null while it is), and how many are made-up samples (`sample`): tell the user about those. {week} Use only these numbers for streaks and rates, and do not scold for what was missed."), json!({ "day": text("YYYY-MM-DD, today or before. Default today.") })),
        look(HISTORY, &["state", "week", "habit"], &format!("What was written day by day, the latest first, at most 500; `more` tells there were more: ask again with an earlier `to`. Days without a line are empty. Also the weeks of that time. {week}"), json!({ "habit_id": { "type": "integer", "description": "Only this habit. Default: all." }, "from": text("YYYY-MM-DD. Default 27 days before `to`."), "to": text("YYYY-MM-DD, today or before. Default today. At most 366 days in all.") })),
        look(REVIEW, &["review.get"], "Looks back on the four weeks before this one: what went well, and for at most three habits why they were hard to keep, the notes on days not done, and a `change` that would help with the percent kept `now` and `then`, had it been so. To make a change use habits_edit `update`, only after the user agrees. `drop_day` means `freq` without that weekday. `left_as_it_is`: the user has decided on the screen against this very change for these four weeks, so do not offer it again. `on_screen`, when there, is the look back the user has on the screen, which may be of earlier weeks: see its `from` and `to`.", json!({})),
    ];
    looks.into_iter().chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

/// The reason a value was refused, and what it can be.
fn plain(field: &str, key: &str) -> String {
    match key {
        "bad.name" => "`name` must not be empty".into(),
        "bad.name_long" => "`name` must be at most 40 characters".into(),
        "bad.motto_long" => "`motto` must be at most 60 characters".into(),
        "bad.note_long" => "`note` must be at most 200 characters".into(),
        "bad.emoji" => format!("`emoji` must be one of: {} or empty", EMOJI.join(" ")),
        "bad.goal" => "an `amount` habit needs a `goal` from 0.01 to 100000 with at most 2 decimals. Ask the user when it is not known".into(),
        "bad.step" => "`step` must be from 0.01 up to the goal, with at most 2 decimals".into(),
        "bad.unit" if field == "unit" => format!("`unit` must be one of: {}", UNITS.join(", ")),
        "bad.unit" => "a custom unit needs `unit_name` of 1 to 10 characters".into(),
        "bad.days" => "`freq` must be days with `days` from 0 (Monday) to 6 (Sunday), weekly with `n`, or interval with `n`".into(),
        "bad.weekly" => "`n` of a weekly `freq` must be 1 to 6. For every day use days".into(),
        "bad.interval" => "`n` of an interval `freq` must be 2 to 30".into(),
        "bad.start" => "`start` must be a day as YYYY-MM-DD, from 90 days ago to 365 days ahead".into(),
        "bad.reminders" => "`reminders` must be at most 4 times as HH:MM, such as 07:30".into(),
        "bad.locked" => format!("`{}` cannot change once there are records. Make a new habit instead", field),
        "bad.amount" => "`amount` must be from 0 to 1000000 with at most 2 decimals".into(),
        "bad.no_amount" => "`amount` is needed. Ask the user when it is not known".into(),
        "bad.date" => "`date` must be a real day as YYYY-MM-DD".into(),
        "bad.future" => "`date` must not be after today".into(),
        "bad.too_old" => "`date` must be within the last 90 days".into(),
        "error.too_much" => "a day can hold at most 1000000".into(),
        "error.active_full" => "at most 50 habits can be in use. Archive one first".into(),
        "error.habits_full" => "there can be at most 200 habits with the archived ones. Delete one first".into(),
        "error.sample_there" => "the sample can be added only when there are no habits, archived ones included".into(),
        "error.habit_gone" => "there is no such habit. Use an id from habits_overview".into(),
        "error.storage" => "it could not be saved on this computer. Try again".into(),
        key => key.into(),
    }
}

/// Keys meant for the screen, in words for the assistant.
fn told(out: Rpc) -> Rpc {
    out.map_err(|e| if e.1.starts_with("error.") { tell(plain("", &e.1)) } else { e })
}

fn reasons(bad: &[Wrong]) -> String {
    bad.iter().map(|(field, key)| plain(field, key)).collect::<Vec<_>>().join("; ")
}

fn stray(v: &Value, what: &str, takes: &[&str]) -> Out<()> {
    let of = v.as_object().ok_or_else(|| tell(format!("{what} must be an object")))?;
    match of.keys().find(|k| !takes.contains(&k.as_str())) {
        Some(k) => Err(tell(format!("{what} does not take `{k}`. It takes: {}", takes.join(", ")))),
        None => Ok(()),
    }
}

fn many<'a>(args: &'a Value, key: &str, most: usize) -> Out<&'a Vec<Value>> {
    args[key].as_array().filter(|x| (1..=most).contains(&x.len())).ok_or_else(|| tell(format!("`{key}` must hold 1 to {most} items")))
}

fn get<'a>(all: &'a [Kept], id: &Value) -> Out<&'a Kept> {
    all.iter().find(|k| json!(k.habit.id) == *id).ok_or_else(|| tell(format!("there is no habit {id}. Use an id from habits_overview")))
}

fn past_day(ctx: &Ctx, v: &Value, key: &str, default: NaiveDate) -> Out<NaiveDate> {
    if v[key].is_null() {
        return Ok(default);
    }
    day::read(&s(v, key)).filter(|d| *d <= ctx.today()).ok_or_else(|| tell(format!("`{key}` must be a real day as YYYY-MM-DD, today ({}) or before", day::write(ctx.today()))))
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn overview(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let on = past_day(ctx, args, "day", ctx.today())?;
    let last = shift(ctx.today(), -7);
    let base = |k: &Kept| {
        let mut v = k.json();
        v["total_days"] = json!(k.life.total(ctx));
        v["away"] = k.life.pauses.iter().map(|(from, to)| json!({ "from": day::write(*from), "to": to.map(day::write) })).collect();
        if k.habit.set.counts {
            v["total_amount"] = num(k.life.past(ctx).map(|(_, r)| r.amount).sum());
        }
        v
    };
    let one = |k: &Kept| {
        let mut v = base(k);
        let place = match k.life.place(ctx, on) {
            Place::Todo => "todo",
            Place::Full => "full",
            Place::Resting => "resting",
        };
        (v["on_day"], v["that_day"]) = (k.record(on), json!(place));
        (v["streak"], v["this_week"], v["last_week"]) = (k.life.streak(ctx).json(), k.life.week(ctx, ctx.today()).json(), k.life.week(ctx, last).json());
        v["last_4_weeks_rate"] = json!(k.life.four(ctx).rate());
        v
    };
    let (archived, active): (Vec<&Kept>, Vec<&Kept>) = all.iter().partition(|k| k.habit.archived);
    let (habits, records) = view::samples(&all);
    let todo: Vec<&&Kept> = active.iter().filter(|k| k.life.place(ctx, on) == Place::Todo).collect();
    let kept = todo.iter().filter(|k| k.life.state(ctx, on) == State::Done).count();
    done(
        format!("{} habits. {kept} of {} done on {}.", active.len(), todo.len(), day::write(on)),
        json!({
            "today": day::write(ctx.today()), "day": day::write(on), "week_start": if ctx.sunday_first { "sunday" } else { "monday" },
            "all_this_week": view::total(ctx, &all, ctx.today()).json(), "all_last_week": view::total(ctx, &all, last).json(),
            "habits": active.into_iter().map(one).collect::<Vec<_>>(), "sample": { "habits": habits, "records": records },
            "archived": archived.into_iter().map(base).collect::<Vec<_>>(),
        }),
    )
}

fn history(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let mut all = habits::all(c)?;
    if !args["habit_id"].is_null() {
        let id = get(&all, &args["habit_id"])?.habit.id;
        all.retain(|k| k.habit.id == id);
    }
    let to = past_day(ctx, args, "to", ctx.today())?;
    let from = past_day(ctx, args, "from", shift(to, -27))?;
    if from > to || (to - from).num_days() >= LONGEST {
        return Err(tell(format!("`from` must not be after `to`, with at most {LONGEST} days in all")));
    }
    let mut rows: Vec<(NaiveDate, Value)> = vec![];
    for k in &all {
        for (on, r) in k.life.past(ctx).filter(|(d, _)| (from..=to).contains(d)) {
            let mut v = habits::record_json(&k.habit, on, Some(r));
            v["name"] = json!(k.habit.set.name);
            v.as_object_mut().map(|o| (o.remove("ver"), o.remove("mark")));
            rows.push((on, v));
        }
    }
    rows.sort_by_key(|x| std::cmp::Reverse(x.0));
    let n = rows.len();
    let weeks = (0..).map(|n| shift(ctx.week_of(from), 7 * n)).take_while(|w| *w <= to).map(|w| {
        let mut v = view::total(ctx, &all, w).json();
        v["from"] = json!(day::write(w));
        v
    });
    done(
        format!("{} records from {} to {}.", n, day::write(from), day::write(to)),
        json!({ "from": day::write(from), "to": day::write(to), "weeks": weeks.collect::<Vec<_>>(), "records": rows.into_iter().take(MOST_LISTED).map(|x| x.1).collect::<Vec<_>>(), "more": n > MOST_LISTED }),
    )
}

fn look_back(c: &Connection, ctx: &Ctx) -> Rpc {
    let all = habits::active(c)?;
    let (days, (from, to)) = (review::written(ctx, &all), review::span(ctx));
    if days < review::NEED {
        return done(format!("Not enough to look back on: something was written on {days} of the last 28 days, and it takes {}.", review::NEED), json!({ "ready": false, "days": days, "need": review::NEED }));
    }
    let shown = review::get(c, ctx)?["result"].take();
    let same_weeks = shown["from"] == json!(day::write(from)) && shown["to"] == json!(day::write(to));
    let left = |card: &Value| same_weeks && shown["cards"].as_array().into_iter().flatten().any(|x| x["kept"] == true && x["habit_id"] == card["habit_id"] && x["change"] == card["change"]);
    let cards: Vec<Value> = review::cards(ctx, &all)
        .iter()
        .map(|x| {
            let mut card = x.json();
            card["left_as_it_is"] = json!(left(&card));
            card
        })
        .collect();
    let mut praise = review::praise(ctx, &all);
    praise.as_object_mut().map(|o| o.remove("sentence"));
    done(
        format!("{} habits to talk about.", cards.len()),
        json!({ "ready": true, "from": day::write(from), "to": day::write(to), "went_well": praise, "habits": cards, "on_screen": on_screen(&shown) }),
    )
}

/// What the person has read in the look back on the screen. It may be of earlier weeks.
fn on_screen(shown: &Value) -> Value {
    if shown.is_null() {
        return Value::Null;
    }
    let cards = shown["cards"].as_array().into_iter().flatten();
    json!({
        "from": shown["from"], "to": shown["to"], "went_well": shown["praise"]["sentence"],
        "habits": cards.map(|x| json!({ "habit_id": x["habit_id"], "sentence": x["sentence"], "reason": x["reason"], "changed": x["applied"] })).collect::<Vec<_>>(),
    })
}

fn record(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let mut batch = Batch::default();
    let mut out = vec![];
    for (n, v) in many(args, "records", MOST_RECORDS)?.iter().enumerate() {
        let at = |e: String| tell(format!("record {}: {e}. Nothing was written.", n + 1));
        stray(v, "a record", &["habit_id", "date", "how", "amount", "note"]).map_err(|e| at(e.1))?;
        // Read anew for each line: an earlier one may be of the same day.
        let k = v["habit_id"].as_i64().map(|id| habits::one(c, id)).transpose()?.flatten().ok_or_else(|| at(plain("", "error.habit_gone")))?;
        if k.habit.archived {
            return Err(at("the habit is archived. Restore it first with habits_edit".into()));
        }
        let read = || -> Result<_, Wrong> {
            let on = if v["date"].is_null() { ctx.today() } else { records::read_day(ctx, &s(v, "date")).map_err(|k| ("date", k))? };
            Ok((on, records::read_note(&v["note"]).map_err(|k| ("note", k))?))
        };
        let (on, note) = read().map_err(|w| at(plain(w.0, w.1)))?;
        let action = Action::of(&s(v, "how")).ok_or_else(|| at("`how` must be add, total, done, missed or skipped".into()))?;
        let amount = || records::read_amount(&v["amount"]).map_err(|k| at(plain("amount", k)));
        let act = match action {
            Action::Done => Press::Done,
            Action::Missed => Press::Missed,
            Action::Skipped => Press::Skipped,
            _ if !k.habit.set.counts => Press::Done,
            Action::Add if v["amount"].is_null() => Press::Add(k.habit.set.step),
            Action::Add => Press::Add(Some(amount()?).filter(|n| *n > 0).ok_or_else(|| at("`amount` to add must be above 0".into()))?),
            Action::Total => Press::Total(amount()?),
        };
        let rec = records::become_of(&k.habit, k.life.records.get(&on), act, note.as_deref()).map_err(|k| at(plain("amount", k)))?;
        let name = k.habit.set.name.clone();
        let mut x = records::put(c, ctx, k, on, rec, &mut batch)?;
        x["name"] = json!(name);
        out.push(x);
    }
    done(format!("{} written.", out.len()), json!({ "records": out }))
}

/// One habit for `habits::check`. `old`: what the fields that are not given stay.
fn whole(v: &Value, old: Option<&Kept>) -> Out<Value> {
    stray(v, "a habit", &FIELDS)?;
    let mut set = old.map_or_else(|| json!({}), |k| k.habit.set.json());
    for (k, x) in v.as_object().into_iter().flatten() {
        set[k.as_str()] = x.clone();
    }
    let counted = ["goal", "unit", "unit_name", "step"].into_iter().find(|k| !v[*k].is_null());
    if set["kind"].is_null() {
        set["kind"] = json!(if counted.is_some() { "amount" } else { "check" });
    }
    if !["check", "amount"].contains(&set["kind"].as_str().unwrap_or_default()) {
        return Err(tell("`kind` must be check or amount"));
    }
    if let Some(k) = counted.filter(|_| set["kind"] == "check") {
        return Err(tell(format!("`{k}` is only for a habit of `kind` amount")));
    }
    if !v["slot"].is_null() && !SLOTS.contains(&s(v, "slot").as_str()) {
        return Err(tell(format!("`slot` must be one of: {}", SLOTS.join(", "))));
    }
    if !v["reminders"].is_null() && !v["reminders"].is_array() {
        return Err(tell(plain("reminders", "bad.reminders")));
    }
    if old.is_some_and(|k| !k.habit.set.counts) && set["kind"] == "amount" {
        (set["goal"], set["step"]) = (v["goal"].clone(), v["step"].clone());
    }
    Ok(set)
}

fn add(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let mut sets = vec![];
    for (n, v) in many(args, "habits", MOST_ADDED)?.iter().enumerate() {
        let at = |e: String| tell(format!("habit {}: {e}. Nothing was made.", n + 1));
        let v = whole(v, None).map_err(|e| at(e.1))?;
        sets.push(habits::check(ctx, &v, None).map_err(|bad| at(reasons(&bad)))?);
    }
    if args["allow_duplicate"] != true {
        let there: Vec<Value> = sets.iter().filter_map(|x| habits::same_name(&all, &x.name, None)).map(|k| json!({ "id": k.habit.id, "name": k.habit.set.name, "archived": k.habit.archived })).collect();
        if !there.is_empty() {
            return done("Nothing was made: a habit with the same name is there already.", json!({ "added": [], "already_there": there }));
        }
    }
    habits::room(&all, sets.len())?;
    let mut batch = Batch::default();
    let ids = sets.iter().map(|x| habits::add(c, ctx, &mut batch, x, false)).collect::<Out<Vec<i64>>>()?;
    let now = habits::all(c)?;
    done(format!("{} habits made.", ids.len()), json!({ "added": now.iter().filter(|k| ids.contains(&k.habit.id)).map(Kept::json).collect::<Vec<_>>(), "already_there": [] }))
}

fn update(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let old = get(&all, &args["habit_id"])?;
    let v = whole(&args["set"], Some(old))?;
    let set = habits::check(ctx, &v, Some(old)).map_err(|bad| tell(format!("{}. Nothing was changed.", reasons(&bad))))?;
    habits::change(c, ctx, &mut Batch::default(), old, &set)?;
    let (was, now) = (old.habit.set.json(), set.json());
    let changed: Map<String, Value> = now.as_object().into_iter().flatten().filter(|(k, v)| was[k.as_str()] != **v).map(|(k, v)| (k.clone(), json!({ "was": was[k.as_str()], "now": v }))).collect();
    let said = if changed.is_empty() { "It was like that already.".to_string() } else { format!("Changed {}.", changed.keys().cloned().collect::<Vec<_>>().join(", ")) };
    let restarts = set.freq.per_week() != old.habit.set.freq.per_week();
    let kept = habits::one(c, old.habit.id)?.map(|k| k.json());
    done(said, json!({ "habit": kept, "changed": changed, "streak_restarts": restarts }))
}

fn put_away(c: &Connection, ctx: &Ctx, args: &Value, away: bool) -> Rpc {
    let all = habits::all(c)?;
    let k = get(&all, &args["habit_id"])?;
    if k.habit.archived == away {
        return done(if away { "It is archived already." } else { "It is in use already." }, json!({ "changed": false }));
    }
    let act = if away { habits::archive } else { habits::restore };
    act(c, ctx, &mut Batch::default(), k)?;
    done(if away { "Archived." } else { "Restored." }, json!({ "changed": true, "id": k.habit.id, "name": k.habit.set.name }))
}

type Work = Box<dyn FnOnce(&Connection, &Ctx) -> Rpc>;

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

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

/// Whatever is written on a habit, as one value to compare.
fn trace(k: &Kept) -> String {
    json!([k.json(), k.life.records.iter().map(|(d, r)| json!([day::write(*d), r.amount, r.mark.as_str(), r.note])).collect::<Vec<_>>()]).to_string()
}

/// What an action that asks would do now. The card is in `lang`, the language the person reads.
fn plan(c: &Connection, ctx: &Ctx, (tool, act): (&str, &Act), args: &Value, lang: &str) -> Out<Plan> {
    let say = |key: &str, vars: &[(&str, String)]| ctx.texts.t(lang, key, vars);
    let n_of = |key: &str, n: usize| say(key, &[("n", n.to_string())]);
    let short = |mut lines: Vec<String>| {
        if lines.len() > NAMED {
            let more = lines.len() - NAMED;
            lines.truncate(NAMED);
            lines.push(n_of("card.more", more));
        }
        lines.join("\n")
    };
    let all = habits::all(c)?;
    Ok(match (tool, act.name) {
        (EDIT_RECORD, _) => {
            let mut days: Vec<(i64, NaiveDate)> = vec![];
            let (mut lines, mut seen) = (vec![], vec![]);
            for v in many(args, "days", MOST_RECORDS)? {
                stray(v, "a day", &["habit_id", "date"])?;
                let k = get(&all, &v["habit_id"])?;
                let on = records::read_day(ctx, &s(v, "date")).map_err(|key| tell(plain("date", key)))?;
                if days.contains(&(k.habit.id, on)) {
                    continue;
                }
                let r = k.life.records.get(&on).ok_or_else(|| tell(format!("nothing is written on {} for habit {}. Nothing was removed.", day::write(on), k.habit.id)))?;
                let what = match r.mark {
                    Mark::Missed => say("status.missed", &[]),
                    Mark::Skipped => say("status.skipped", &[]),
                    Mark::None if r.amount == 0 => say("status.empty", &[]),
                    Mark::None if !k.habit.set.counts => say("status.done", &[]),
                    Mark::None => ctx.texts.amount(lang, &k.habit.set, r.amount),
                };
                let what = if r.note.is_empty() { what } else { say("card.with_note", &[("what", what), ("note", r.note.clone())]) };
                lines.push(say("card.record_line", &[("habit", k.habit.set.name.clone()), ("day", day::write(on)), ("what", what)]));
                seen.push(format!("{} {} {on} {} {} {}", k.habit.id, k.habit.set.name, r.amount, r.mark.as_str(), r.note));
                days.push((k.habit.id, on));
            }
            let work: Work = Box::new(move |c, _| {
                let mut batch = Batch::default();
                for (id, on) in &days {
                    batch.record(c, *id, *on, None)?;
                }
                done(format!("{} days cleared.", days.len()), json!({ "cleared": days.iter().map(|(id, on)| json!({ "habit_id": id, "date": day::write(*on) })).collect::<Vec<_>>() }))
            });
            Plan { title: say("card.clear_record", &[]), rows: vec![(say("card.record", &[]), short(lines))], stamp: stamp(&seen), work }
        }
        (EDIT, _) => {
            let mut found: Vec<&Kept> = vec![];
            for id in many(args, "habit_ids", MOST_DELETED)? {
                let k = get(&all, id)?;
                if !found.iter().any(|x| x.habit.id == k.habit.id) {
                    found.push(k);
                }
            }
            let line = |k: &&Kept| say("card.habit_line", &[("habit", k.habit.set.name.clone()), ("days", n_of("card.days", k.life.records.len()))]);
            let (rows, ids) = (vec![(say("card.habit", &[]), short(found.iter().map(line).collect()))], found.iter().map(|k| k.habit.id).collect::<Vec<_>>());
            let traces: Vec<String> = found.iter().map(|k| trace(k)).collect();
            let work: Work = Box::new(move |c, _| {
                ids.iter().try_for_each(|id| habits::delete(c, *id))?;
                done(format!("{} habits removed.", ids.len()), json!({ "removed": ids }))
            });
            Plan { title: say("card.delete", &[]), rows, stamp: stamp(&traces), work }
        }
        _ => {
            let (n, days) = view::samples(&all);
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let traces: Vec<String> = all.iter().filter(|k| k.habit.sample).map(trace).collect();
            let rows = vec![(say("card.habits", &[]), n_of("card.count", n)), (say("card.record", &[]), n_of("card.days", days))];
            Plan { title: say("card.clear_sample", &[]), rows, stamp: stamp(&traces), work: Box::new(|c, ctx| done("The sample is gone.", sample::clear(c, ctx)?)) }
        }
    })
}

fn edit(c: &Connection, ctx: &Ctx, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let tool = edit_of(name)?;
    let act = tool.act_of(args)?;
    if act.asks {
        if outside {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
        }
        let plan = plan(c, ctx, (name, act), args, &ctx.lang)?;
        if given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        return (plan.work)(c, ctx);
    }
    match (name, act.name) {
        (EDIT, "add") => add(c, ctx, args),
        (EDIT, "update") => update(c, ctx, args),
        (EDIT, action) => put_away(c, ctx, args, action == "archive"),
        (EDIT_RECORD, _) => record(c, ctx, args),
        (SETTINGS, _) => {
            let day = args["week_start"].as_str().filter(|d| ["monday", "sunday"].contains(d)).ok_or_else(|| tell("`week_start` must be monday or sunday"))?;
            db::put_setting(c, "week_start", &json!(day))?;
            db::bump(c)?;
            done(format!("A week begins on {day}."), json!({ "week_start": day, "was": if ctx.sunday_first { "sunday" } else { "monday" } }))
        }
        _ => {
            sample::load(c, ctx)?;
            done("Sample habits added. They are made up.", json!({ "habits": view::samples(&habits::all(c)?).0 }))
        }
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let none = json!({});
    let args = if args.is_null() { &none } else { args };
    let takes = |keys: &[&str]| stray(args, name, keys);
    told(match name {
        OVERVIEW => takes(&["day"]).and_then(|()| app.look(|c, ctx| overview(c, ctx, args))),
        HISTORY => takes(&["habit_id", "from", "to"]).and_then(|()| app.look(|c, ctx| history(c, ctx, args))),
        REVIEW => takes(&[]).and_then(|()| app.look(look_back)),
        _ => app.write(|c, ctx| edit(c, ctx, name, args, stamp, outside)),
    })
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let act = edit_of(name)?.act_of(args)?;
    if !act.asks {
        return Err(tell(format!("{name} shows no card for this")));
    }
    app.look(|c, ctx| {
        let plan = plan(c, ctx, (name, act), args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    })
}
