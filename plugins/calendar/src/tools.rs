//! What an assistant can do here: the same data and actions as the screen, with the same checks. No tool asks a model.
use crate::acts;
use crate::answers::{self, FOUND, SHOWN};
use crate::app::App;
use crate::book::{COLORS, MOST};
use crate::others::SOURCES;
use crate::rpc::{Fault, Out, Rpc};
use crate::shape::{self, schema, tell, ticks};
use serde_json::{Map, Value, json};

const VIEW: &str = "calendar_view";
const EVENTS: &str = "calendar_events";
const LISTS: &str = "calendar_lists";
pub const EDIT: &str = "calendar_edit";
pub const EDIT_LIST: &str = "calendar_edit_list";
pub const SETTINGS: &str = "calendar_settings";
pub const SAMPLE: &str = "calendar_sample";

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

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false, covers }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 4] = [
    Edit { name: EDIT, does: "Changes the user's own events. A date of another place is changed where it came from.", acts: &[
        act("add", "Adds 1 to 50 events, all or none. An event that is already there (same title, start date and start time) is left out and named in `already_there`.", &["events"], &["allow_duplicate"], &["event.save", "save", "look.add"]),
        act("update", "Changes the given fields of one event. For one that repeats, `only` changes a single occurrence and leaves the rest.", &["id", "set"], &["only"], &["event.save"]),
        asks(act("delete", "Removes 1 to 50 events. With one id of an event that repeats, `only` removes a single occurrence.", &["ids"], &["only"], &["event.delete"])),
    ] },
    Edit { name: EDIT_LIST, does: "Changes the calendars the user sorts events into. Look with calendar_lists first.", acts: &[
        act("add", "Adds a calendar, 12 at most.", &["name"], &["color"], &["list.save"]),
        act("update", "Changes the name or the color of a calendar, or shows and hides its events.", &["list"], &["name", "color", "on"], &["list.save", "show"]),
        asks(act("delete", "Removes a calendar. Its events are kept and go to the calendar in `to`.", &["list", "to"], &[], &["list.delete"])),
    ] },
    Edit { name: SETTINGS, does: "What the calendar shows besides the user's own events.", acts: &[
        act("show_places", "Turns the dates of other places on or off. One that is off is not read at all.", &["places", "on"], &[], &["show"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up events and dates to look around with.", acts: &[
        act("load", "Fills them in. Refused when the user has any event.", &[], &[], &["sample.load"]),
        asks(act("clear", "Removes them. What the user added or changed stays.", &[], &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 11] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("clock.set", "Puts another moment in place of now, for the pictures of the plugin's page and the tests. No button does it."),
    ("event.restore", "Brings an event back right after it was deleted on the screen, from what the screen still holds."),
    ("undo", "Takes back the events just saved from a text, right after the click on the screen."),
    ("read", "Has a model find events in a pasted text. The assistant reads the text itself and calls calendar_edit."),
    ("read.stop", "Stops that reading."),
    ("draft.save", "Keeps the text the person is writing and the rows they are checking until they come back to them."),
    ("sample.text", "Puts a made-up text in the box, for the person to try what pasting does."),
    ("look.run", "Has a model word the cards of the next 7 days. The assistant has the same overlaps, deadlines and free times from calendar_view."),
    ("look.stop", "Stops that."),
    ("look.undo", "Takes back the time just added from a card, right after the click on the screen."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 4] = [
    ("settings", &[LISTS, VIEW], &[SETTINGS], "It also holds what is the plugin's own: the app's language and settings, a counter, the text being written on the screen, and the cards of the next 7 days, whose facts calendar_view gives."),
    ("lists", &[LISTS, VIEW], &[EDIT_LIST], ""),
    ("events", &[EVENTS, VIEW], &[EDIT, EDIT_LIST, SAMPLE], ""),
    ("sample_dates", &[VIEW], &[SAMPLE], ""),
];

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn fields() -> Value {
    let repeat = json!({
        "type": ["object", "null"], "additionalProperties": false, "required": ["every", "unit"], "description": "How often it comes round. Null or left out: once.",
        "properties": {
            "every": { "type": "integer", "minimum": 1, "maximum": 99, "description": "2 with `week` is every other week." }, "unit": { "type": "string", "enum": ["day", "week", "month", "year"] },
            "days": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": 7 }, "description": "Only for `week`: 1 is Monday, 7 is Sunday. Default: the weekday of `start`." },
            "until": text("The last day it may come round on, YYYY-MM-DD."),
        },
    });
    json!({
        "title": text("At most 80 characters."), "list": { "type": "integer", "description": "Id of one of the user's calendars, from calendar_lists. Default: the one used last." },
        "start": text("First day, YYYY-MM-DD."), "end": text("Last day, that day included. Default: the same day."),
        "start_time": text("HH:MM. Null or left out: all day."), "end_time": text("HH:MM on the last day. Default: an hour after `start_time`."),
        "place": text("Only when it is known. At most 80 characters."), "note": text("At most 1000 characters."), "repeat": repeat,
        "prepares": text("For time set aside for a deadline of another place: its `key` from calendar_view."),
    })
}

fn props() -> Value {
    let mut set = fields();
    set.as_object_mut().map(|o| o.remove("prepares"));
    json!({
        "events": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(fields(), &["title", "start"]) },
        "allow_duplicate": { "type": "boolean", "description": "Adds events although the same ones are there." },
        "id": { "type": "integer", "description": "`id` of an event, from calendar_view or calendar_events." },
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "`id`s of events, from calendar_view or calendar_events." },
        "only": text("YYYY-MM-DD, the `start` of the one occurrence meant, from calendar_view. Without it, every occurrence."),
        "set": schema(set, &[]),
        "places": { "type": "array", "items": { "type": "string", "enum": SOURCES.each_ref().map(|x| x.id) }, "minItems": 1, "maxItems": SOURCES.len() },
        "on": { "type": "boolean", "description": "true shows, false hides." },
        "list": { "type": "integer", "description": "Id of a calendar, from calendar_lists." },
        "to": { "type": "integer", "description": "Id of the calendar the events go to." },
        "name": text("At most 20 characters, not the name of another calendar."), "color": { "type": "string", "enum": COLORS },
    })
}

impl Act {
    fn schema(&self) -> Value {
        let all = props();
        let takes = self.needs.iter().chain(self.may);
        schema(Value::Object(takes.map(|k| (k.to_string(), all[*k].clone())).collect()), self.needs)
    }
}

impl Edit {
    /// `None` when nothing is left that needs no card. `outside`: for assistants outside the app, where no card can be shown.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for a in &acts {
            props.extend(a.schema()["properties"].as_object().cloned().unwrap_or_default());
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
        acts::elsewhere(args)?;
        let mut given = args.as_object().cloned().unwrap_or_default();
        given.remove("action");
        shape::fields(&act.schema(), &given, name, "").map_err(|e| Fault(e.0, format!("{}. Nothing was done.", e.1)))?;
        Ok(act)
    }
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

struct Look {
    name: &'static str,
    about: String,
    props: Value,
    covers: &'static [&'static str],
}

fn looks(outside: bool) -> [Look; 3] {
    let what = if outside {
        "Only the user's own events: dates of other places can be read only inside the app."
    } else {
        "The user's own events, and the dates of other places that are on: task deadlines, subscription payments, work notes, the class timetable, application deadlines and interviews, invoices to be paid by clients, and posts of the content calendar that are still to go up (`place` is their channels)."
    };
    [
        Look { name: VIEW, covers: &["state", "glance", "others.read"],
            about: format!("What is on the calendar from one day to another, by day, each occurrence of its own. {what} Events of calendars that are off are left out here and in the free times. Also which events overlap, the free times from now on (between 09:00 and 21:00, an hour or longer), the user's calendars, the state of each other place, and whether made-up sample events are mixed in (`sample`). At most {SHOWN} items; `more` tells how many were left out."),
            props: json!({ "from": text("First day, YYYY-MM-DD. Default: today."), "to": text("Last day, at most 62 days in all. Default: 6 days after `from`."), "q": text("Only items with these letters in the title.") }) },
        Look { name: EVENTS, covers: &["event.get"],
            about: format!("Finds the user's own events with everything written in them: the note, how they repeat, the days taken out of a repeat (`taken_out`), the deadline they prepare for. One row for an event that repeats, with its first day as `start`. Calendars that are off too, and no limit of days. The earliest first, at most {FOUND}; `more` tells how many come after them."),
            props: json!({
                "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": FOUND, "description": "Only these events." }, "q": text("Only events with these letters in the title, the place or the note."),
                "list": { "type": "integer", "description": "Only this calendar, by its id from calendar_lists." }, "from": text("Only events that are on on this day or later, YYYY-MM-DD."), "to": text("Only events that are on on this day or earlier."),
                "skip": { "type": "integer", "minimum": 0, "description": "How many of them you have already." },
            }) },
        Look { name: LISTS, covers: &["state"],
            about: "The calendars the user sorts events into, with name, color, how many events each holds and whether it is shown (`on`), which one was used last, which other places are shown, and whether the screen is on the month or the week.".into(),
            props: json!({}) },
    ]
}

pub fn list(outside: bool) -> Vec<Value> {
    let look = |l: Look| {
        let mut tool = json!({ "name": l.name, "annotations": { "readOnlyHint": true }, "description": l.about, "inputSchema": schema(l.props, &[]) });
        if !outside {
            tool["covers"] = json!(l.covers);
        }
        tool
    };
    looks(outside).into_iter().map(look).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    if let Some(look) = looks(outside).into_iter().find(|l| l.name == name) {
        shape::fields(&schema(look.props, &[]), &args.as_object().cloned().unwrap_or_default(), name, "")?;
        return match name {
            VIEW => answers::view(app, args, outside),
            EVENTS => answers::events(&app.db()?, args),
            _ => answers::lists(&app.db()?),
        };
    }
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let e = app.env();
    app.change(|c| {
        if !act.asks {
            return acts::run(app, c, name, act.name, args);
        }
        let plan = acts::plan(name, c, args, &e.texts, &e.lang)?;
        match given {
            Some(stamp) if *stamp == json!(plan.stamp) => (plan.work)(c),
            Some(_) => Err(tell("What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card.")),
            None => Err(tell("This needs the user's approval on a card in the app. Nothing was done.")),
        }
    })
}

/// The screen's text keys mean nothing to an assistant.
fn in_english(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { Fault(e.0, app.env().texts.t("en", &e.1, &[])) } else { e }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| in_english(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if !edit_of(name)?.act_of(args)?.asks {
        return Ok(json!({ "title": "", "rows": [], "stamp": "" }));
    }
    let plan = acts::plan(name, &app.db()?, args, &app.env().texts, lang).map_err(|e| in_english(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
