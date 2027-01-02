//! What an assistant can do here: the same data and actions as the screen, one tool to read and one to change for each kind of thing.
//! What cannot be taken back shows a card first.
use crate::acts;
use crate::answers;
use crate::app::App;
use crate::clean::UNITS;
use crate::fits::wrong;
use crate::house::{House, KINDS};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, int};
use serde_json::{Map, Value, json};

const HOME: &str = "house_chores_home";
const MEMBERS: &str = "house_chores_members";
const ROOMS: &str = "house_chores_rooms";
const TASKS: &str = "house_chores_tasks";
pub const SCHEDULE: &str = "house_chores_schedule";
const HISTORY: &str = "house_chores_history";
pub const EDIT_MEMBER: &str = "house_chores_edit_member";
pub const EDIT_ROOM: &str = "house_chores_edit_room";
pub const EDIT_TASK: &str = "house_chores_edit_task";
pub const EDIT_SCHEDULE: &str = "house_chores_edit_schedule";
pub const EDIT_RECORD: &str = "house_chores_edit_record";
pub const SETTINGS: &str = "house_chores_settings";
pub const SAMPLE: &str = "house_chores_sample";
/// Tasks in one call.
const MOST: usize = 60;
pub const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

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

const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &["by"], asks: true, covers }
}

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 7] = [
    Edit { name: EDIT_MEMBER, does: "Changes the people who share the home, how much each does on a weekday, and when each is told about their day. Limited people can only set their own alarm.", acts: &[
        act("add", "Adds a person. `limited` is for a child: what they do is finished after someone else accepts it. The first person leads the house.", &["name"], &["limited", "hint", "photo", "by"], &["member.add", "start"]),
        act("update", "Changes a person. Only the leader changes others.", &["member"], &["name", "limited", "hint", "photo", "by"], &["member.update"]),
        act("set_points", "Sets how much effort a person does on each weekday. 0 is a day off. The plan is made again.", &["member", "points"], &["by"], &["member.points"]),
        act("set_alarm", "Sets the time a person is told about the tasks left that day. Empty text turns it off. Notices show only while the app runs.", &["member", "at"], &["by"], &["member.alarm"]),
        asking("delete", "Removes a person. Only the leader can, and the leader stays.", &["member"], &["member.delete"]),
    ] },
    Edit { name: EDIT_ROOM, does: "Changes the rooms of the home. The tasks in them are changed with house_chores_edit_task.", acts: &[
        act("add", "Makes a room without tasks. Without `name` it is called after its kind.", &["kind"], &["name", "members", "by"], &["room.add", "bulk.add"]),
        act("copy", "Makes a copy of a room with its people and tasks, without the records.", &["room", "name"], &["by"], &["room.copy"]),
        act("update", "Changes a room. `members` are the people for all its tasks that have no people of their own; empty means anyone.", &["room"], &["kind", "name", "members", "by"], &["room.update"]),
        asking("delete", "Removes a room with its tasks. Records and points stay.", &["room"], &["room.delete"]),
    ] },
    Edit { name: EDIT_TASK, does: "Changes the tasks: what has to be done in a room, how often, how hard it is and who may do it. For who does it on which day use house_chores_edit_schedule, for work that was done house_chores_edit_record.", acts: &[
        act("add", "Adds 1 to 60 tasks to a room, all or none.", &["room", "tasks"], &["by"], &["task.add", "bulk.add"]),
        act("update", "Changes only the given fields of a task. Its type cannot change.", &["task", "change"], &["by"], &["task.update", "split.apply"]),
        asking("delete", "Removes a task. Its records and points stay.", &["task"], &["task.delete"]),
    ] },
    Edit { name: EDIT_SCHEDULE, does: "Changes the plan of the seven days from today: who does which task on which day.", acts: &[
        act("assign", "With `task`, puts the task on a person's day (today without `day`) and pins it there, taking it from whoever had it that day. With `row`, moves that line of the plan to a person, also to another day.", &["member"], &["task", "row", "day", "by"], &["plan.give", "plan.add", "tell.apply"]),
        act("unassign", "Takes a line off its day. The task does not come back to that day by itself.", &["row"], &["by"], &["plan.remove", "plan.give"]),
        act("pin", "Pins a line, so it stays when the plan is made again, or lets it go.", &["row", "pinned"], &["by"], &["plan.pin"]),
        act("remind", "Sets the time to tell about one line of the plan, and pins it. Empty text removes the time. Notices show only while the app runs.", &["row", "at"], &["by"], &["plan.remind"]),
        asking("replan", "Makes the plan again from today. Lines without a pin may move.", &[], &["plan.replan"]),
    ] },
    Edit { name: EDIT_RECORD, does: "Writes down that a task was done, and changes what was written down.", acts: &[
        act("complete", "Marks a task done by `by`, on `day` or today. When it was done that day already nothing happens without `again`.", &["task"], &["day", "again", "by"], &["done", "tell.apply"]),
        asking("review", "Accepts or turns down what a limited person did. `by` must not be limited.", &["record", "ok"], &["review"]),
        asking("delete", "Removes one record of finished work, with its points.", &["record"], &["record.delete"]),
    ] },
    Edit { name: SETTINGS, does: "How the screen shows the home on this computer. house_chores_home tells how it is set now.", acts: &[
        act("switch_member", "Changes who uses the screen now.", &["member"], &[], &["view.set"]),
        act("set_view", "Changes what the screen shows and in which order. Give at least one.", &[], &["only_mine", "everyone", "dirty_rooms_first", "task_order"], &["view.set"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up family to look around with.", acts: &[
        act("load", "Fills an empty house with it.", &[], &[], &["sample.load"]),
        asking("clear", "Removes it. What people added themselves stays.", &[], &["sample.clear"]),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 7] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("suggest", "A fixed list of usual chores for a kind of room, to tick on the screen. The assistant names tasks itself in house_chores_edit_task."),
    ("bulk.read", "Has a model turn a note into rooms and tasks. The assistant reads the note itself and calls house_chores_edit_room and house_chores_edit_task."),
    ("split.read", "Has a model propose who may do which task. The assistant proposes it itself, from what the reading tools tell about the people, the tasks and the records."),
    ("tell.read", "Has a model read a sentence about the plan. The assistant reads it itself and calls house_chores_edit_schedule and house_chores_edit_record."),
    ("split.undo", "Takes the new people back right after the click on the screen. The answers of the tools hold what was there before."),
    ("plan.restore", "Takes a change of the plan back right after the click on the screen. The answers of the tools hold the line as it was before."),
];

/// Every table: the tools that read it, the ones that change it, and what no tool shows.
const DATA: [(&str, &[&str], &[&str], &str); 9] = [
    ("settings", &[HOME], &[SETTINGS], "It also holds what is the plugin's own: the language and settings of the app, a counter of changes and the day the plan was last made."),
    ("members", &[HOME, MEMBERS], &[EDIT_MEMBER, SAMPLE], ""),
    ("rooms", &[HOME, ROOMS], &[EDIT_ROOM, SAMPLE], ""),
    ("room_members", &[ROOMS, TASKS], &[EDIT_ROOM, SAMPLE], ""),
    ("tasks", &[TASKS], &[EDIT_TASK, EDIT_ROOM, EDIT_RECORD, SAMPLE], ""),
    ("task_members", &[TASKS], &[EDIT_TASK, EDIT_ROOM, SAMPLE], ""),
    ("plan", &[SCHEDULE], &[EDIT_SCHEDULE, EDIT_RECORD, EDIT_MEMBER, EDIT_TASK, SAMPLE], ""),
    ("skips", &[SCHEDULE], &[EDIT_SCHEDULE], ""),
    ("records", &[HISTORY, SCHEDULE], &[EDIT_RECORD, SAMPLE], ""),
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn id(what: &str) -> Value {
    json!({ "type": "integer", "description": what })
}

fn day(what: &str) -> Value {
    json!({ "type": "string", "description": format!("{what} YYYY-MM-DD.") })
}

fn flag(what: &str) -> Value {
    json!({ "type": "boolean", "description": what })
}

fn skip() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "How many of them you have already." })
}

fn task_props() -> Value {
    json!({
        "name": { "type": "string", "description": "At most 60 characters." },
        "type": { "type": "string", "enum": ["repeat", "once", "demand"], "description": "`repeat` needs every and unit, `once` needs due, `demand` is done when needed and never planned by itself." },
        "every": { "type": "integer", "minimum": 1, "maximum": 999 },
        "unit": { "type": "string", "enum": UNITS },
        "due": day("From today on."),
        "effort": { "type": "integer", "minimum": 1, "maximum": 3, "description": "1 easy to 3 hard. Also the points." },
        "memo": { "type": "string", "description": "At most 500 characters." },
        "state": { "type": "number", "minimum": 0, "maximum": 1, "description": "How clean it is now, 0 dirty to 1 clean. Only for `repeat`." },
        "members": { "type": "array", "items": { "type": "integer" }, "description": "Who may do it. Empty follows the room." },
        "rotate": flag("They take turns. Only for `repeat`."),
        "turn": id("Whose turn is next, a member id."),
        "must": flag("Goes into the plan on its day even when the day is full."),
        "days": { "type": "array", "items": { "type": "string", "enum": WEEK }, "description": "Only on these weekdays. For several days of each week use every 1, unit day. Empty means any day." },
        "months": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": 12 }, "description": "Only in these months. Empty means all year." }
    })
}

fn all_props() -> Value {
    let mut change = task_props();
    change["room"] = id("Moves the task to this room.");
    if let Some(c) = change.as_object_mut() {
        c.remove("type");
    }
    json!({
        "by": id("Member id of the person who does this. Without it, the person who uses the screen now."),
        "member": id("Member id, from house_chores_home."),
        "room": id("Room id, from house_chores_home."),
        "task": id("Task id, from house_chores_tasks."),
        "row": id("Id of a line of the plan, from house_chores_schedule."),
        "record": id("Record id, from house_chores_history."),
        "name": { "type": "string", "description": "At most 20 characters for a person, 40 for a room." },
        "limited": { "type": "boolean" },
        "hint": { "type": "string", "description": "What AI should know when it shares out tasks, such as age or what they cannot do. At most 200 characters." },
        "photo": { "type": "string", "description": "`face:1` to `face:12`." },
        "points": { "type": "array", "items": { "type": "integer", "minimum": 0, "maximum": 99 }, "minItems": 7, "maxItems": 7, "description": "Seven numbers from Monday to Sunday." },
        "at": { "type": "string", "description": "HH:MM, 24 hours, or an empty text." },
        "kind": { "type": "string", "enum": KINDS },
        "members": { "type": "array", "items": { "type": "integer" }, "description": "Member ids." },
        "tasks": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(task_props(), &["name", "type"]) },
        "change": schema(change, &[]),
        "day": day("Up to a year ago for work that was done, one of the seven days from today for the plan."),
        "again": { "type": "boolean" },
        "pinned": { "type": "boolean" },
        "ok": flag("true accepts, false turns down."),
        "only_mine": flag("The rooms show only the tasks the person who uses the screen may do."),
        "everyone": flag("The day shows everyone's tasks and not only those of the person who uses the screen."),
        "dirty_rooms_first": flag("The dirtiest room stands first, else the order they were made in."),
        "task_order": { "type": "string", "enum": ["dirty", "hard", "often", "name", "added"], "description": "The order of the tasks in a room." }
    })
}

impl Edit {
    /// `None` when nothing is left that needs no card.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let named = |label: &str, list: &[&str]| if list.is_empty() { String::new() } else { format!(" {label} `{}`.", list.join("`, `")) };
            format!("- `{}`: {}{}{}{}", a.name, a.does, named("Needs", a.needs), named("May take", a.may), if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = all_props();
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
        let refuse = |why: String| tell(format!("{why}. Nothing was changed."));
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| refuse(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let all = all_props();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string" }))]);
        props.extend(act.needs.iter().chain(act.may).map(|k| (k.to_string(), all[*k].clone())));
        match wrong(args, &schema(Value::Object(props), act.needs), "") {
            Some(why) => Err(refuse(format!("`{name}`: {why}"))),
            None => Ok(act),
        }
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

/// The tools that only read: name, the methods it does the work of, what it tells, and what it takes.
fn looks() -> [(&'static str, &'static [&'static str], &'static str, Value); 6] {
    [
        (
            HOME,
            &["state"],
            "Look here first. The home at a glance: today's date, who uses the screen now, the ids and names of the people and rooms, how clean each room is (0 to 100), how many tasks wait for a check, how the screen is set (`view`) and whether made-up sample data is in. Also the effort a week needs (`need`), what all people can do (`have`), what is missing (`short`) and the points a person needs each day for the daily tasks (`least_a_day`).",
            json!({}),
        ),
        (MEMBERS, &["state"], "The people of the home with everything kept about them: role, what AI should know (`hint`), points for each weekday from Monday, and the time they are told about their day (`alarm`).", json!({})),
        (ROOMS, &["state"], "The rooms with their kind, the people for their tasks (`members`), the number of tasks and how clean they are (0 to 100).", json!({})),
        (
            TASKS,
            &["state"],
            "The tasks of the home, at most 200; `more` tells how many come after them. Each has how clean it is (0 to 100), the last day it was done, the day it is due, who may do it (`able`), the people chosen for it alone (`members`) and whose turn it is.",
            json!({ "find": { "type": "string", "description": "Only tasks with this text in their name." }, "room": id("Only tasks of this room."), "member": id("Only tasks this person may do now."), "skip": skip() }),
        ),
        (
            SCHEDULE,
            &["day", "plan.text"],
            "The plan of one day: lines still to do with their `row` ids, what was done, points done of all points, how full each person's day is (`loads`) and the tasks somebody took off that day (`taken_off`). `text` is the same list as a message to send. The plan covers seven days from today; earlier days have only what was done.",
            json!({ "day": day("Without it, today."), "member": id("Whose day. Without it, the person who uses the screen now."), "all": flag("Everyone's day.") }),
        ),
        (
            HISTORY,
            &["records", "board", "waiting"],
            "Who did what and when, the newest first, at most 200; `more` tells how many are older. Also the ranking by points, and everything limited people did that waits for a check (`waiting`), from any day.",
            json!({ "from": day("First day. Without it, 30 days ago."), "until": day("Last day. Without it, today."), "member": id("Only this person."), "skip": skip(),
                "span": { "type": "string", "enum": ["week", "month", "year", "all"], "description": "For the ranking. Without it, this week." } }),
        ),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let looks = looks().into_iter().map(|(name, covers, about, props)| {
        let mut tool = json!({ "name": name, "description": about, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, &[]) });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    });
    looks.chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

/// Everything named by an id has to be there.
pub fn known(h: &House, args: &Value) -> Out<()> {
    let ask = |key: &str, ok: &dyn Fn(i64) -> bool, from: &str| match &args[key] {
        Value::Null => Ok(()),
        v => match int(v) {
            Some(id) if ok(id) => Ok(()),
            _ => Err(tell(format!("No {key} {v}. Ids are in {from}. Nothing was changed."))),
        },
    };
    ask("by", &|id| h.member(id).is_some(), HOME)?;
    ask("member", &|id| h.member(id).is_some(), HOME)?;
    ask("room", &|id| h.room(id).is_some(), HOME)?;
    ask("task", &|id| h.task(id).is_some(), TASKS)
}

fn change(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    app.write(int(&args["by"]), |d| {
        known(&d.house()?, args)?;
        let plan = acts::plan(d, (edit.name, act.name, act.asks), args, &d.env.lang)?;
        if act.asks && given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would change is different now from what the user approved, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        acts::work(d, plan)
    })
}

pub fn call(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let args = if args.is_null() { &json!({}) } else { args };
    let out = match looks().into_iter().find(|l| l.0 == name) {
        Some((.., props)) => match wrong(args, &schema(props, &[]), "") {
            Some(why) => Err(tell(why)),
            None => app.read(None, |d| match name {
                HOME => answers::home(d),
                MEMBERS => answers::members(d),
                ROOMS => answers::rooms(d),
                TASKS => answers::tasks(d, args),
                SCHEDULE => answers::day(d, args),
                _ => answers::history(d, args),
            }),
        },
        None => change(app, name, args, given, outside),
    };
    out.map_err(|e| plain_error(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let edit = edit_of(name)?;
        let act = edit.act_of(args)?;
        app.read(int(&args["by"]), |d| {
            known(&d.house()?, args)?;
            let plan = acts::plan(d, (edit.name, act.name, act.asks), args, lang)?;
            let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
            Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
        })
    };
    make().map_err(|e| plain_error(app, e))
}

/// The screen gets the key of a message, the assistant gets the message.
fn plain_error(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { Fault(e.0, format!("{} Nothing was changed.", app.env().texts.t("en", &e.1, &[]))) } else { e }
}
