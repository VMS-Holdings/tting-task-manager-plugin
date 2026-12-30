//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::{self, App};
use crate::clean::UNITS;
use crate::done;
use crate::house::{Desk, House, KINDS, Task, Type};
use crate::log;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, int, s, user};
use crate::sample;
use crate::schedule;
use crate::time::{day_of, plus, read_clock, read_day, start_of};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const HOME: &str = "house_chores_home";
const SCHEDULE: &str = "house_chores_schedule";
const HISTORY: &str = "house_chores_history";
const EDIT: &str = "house_chores_edit";
/// Tasks in one call.
const MOST: usize = 60;
const RECORDS: i64 = 200;
const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// One action of `house_chores_edit`.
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

const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &[], asks: true }
}

const ACTS: [Act; 23] = [
    act(
        "add_member",
        "Adds a person. `limited` is for a child: what they do is finished after someone else accepts it. The first person leads the house.",
        &["name"],
        &["limited", "hint", "photo"],
    ),
    act("update_member", "Changes a person. Only the leader changes others.", &["member"], &["name", "limited", "hint", "photo"]),
    act("set_points", "Sets how much effort a person does on each weekday. 0 is a day off.", &["member", "points"], &[]),
    act("set_alarm", "Sets the time a person is told about the tasks left that day. Empty text turns it off. Notices show only while the app runs.", &["member", "at"], &[]),
    act("add_room", "Makes a room, with tasks when given. Without `name` it is called after its kind.", &["kind"], &["name", "members", "tasks"]),
    act("copy_room", "Makes a copy of a room with its people and tasks, without the records.", &["room", "name"], &[]),
    act("update_room", "Changes a room. `members` are the people for all its tasks that have no people of their own; empty means anyone.", &["room"], &["kind", "name", "members"]),
    act("add_tasks", "Adds 1 to 60 tasks to a room.", &["room", "tasks"], &[]),
    act("update_task", "Changes only the given fields of a task. Its type cannot change.", &["task", "change"], &[]),
    act("complete", "Marks a task done by `by`, on `day` or today. When it was done that day already nothing happens without `again`.", &["task"], &["day", "again"]),
    act(
        "assign",
        "Puts a task on a person's day and pins it there, taking it from whoever had it that day. With `row` it moves that line of the plan, also to another day.",
        &["member"],
        &["task", "row", "day"],
    ),
    act("unassign", "Takes a line off its day. The task does not come back to that day by itself.", &["row"], &[]),
    act("pin", "Pins a line, so it stays when the plan is made again, or lets it go.", &["row", "pinned"], &[]),
    act("remind", "Sets the time to tell about one line of the plan, and pins it. Empty text removes the time.", &["row", "at"], &[]),
    act("switch_member", "Changes who uses the screen now.", &["member"], &[]),
    act("load_sample", "Fills an empty house with a made-up family to look around.", &[], &[]),
    asking("review", "Accepts or turns down what a limited person did. `by` must not be limited.", &["record", "ok"]),
    asking("replan", "Makes the plan again from today. Lines without a pin may move.", &[]),
    asking("delete_task", "Removes a task. Its records and points stay.", &["task"]),
    asking("delete_room", "Removes a room with its tasks. Records and points stay.", &["room"]),
    asking("delete_member", "Removes a person. Only the leader can, and the leader stays.", &["member"]),
    asking("delete_record", "Removes one record of finished work, with its points.", &["record"]),
    asking("clear_sample", "Removes the made-up family. What people added themselves stays.", &[]),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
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
        "rotate": { "type": "boolean", "description": "They take turns. Only for `repeat`." },
        "turn": id("Whose turn is next, a member id."),
        "must": { "type": "boolean", "description": "Goes into the plan on its day even when the day is full." },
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
        "task": id("Task id, from house_chores_home."),
        "row": id("Id of a line of the plan, from house_chores_schedule."),
        "record": id("Record id, from house_chores_history."),
        "name": { "type": "string" },
        "limited": { "type": "boolean" },
        "hint": { "type": "string", "description": "What AI should know when it shares out tasks, such as age or what they cannot do. At most 200 characters." },
        "photo": { "type": "string", "description": "`face:1` to `face:12`." },
        "points": { "type": "array", "items": { "type": "integer", "minimum": 0, "maximum": 99 }, "minItems": 7, "maxItems": 7, "description": "Seven numbers from Monday to Sunday." },
        "at": { "type": "string", "description": "HH:MM, 24 hours, or an empty text." },
        "kind": { "type": "string", "enum": KINDS },
        "members": { "type": "array", "items": { "type": "integer" } },
        "tasks": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(task_props(), &["name", "type"]) },
        "change": { "type": "object", "properties": change, "additionalProperties": false },
        "day": day("For `complete` up to a year ago, for `assign` one of the seven days from today."),
        "again": { "type": "boolean" },
        "pinned": { "type": "boolean" },
        "ok": { "type": "boolean", "description": "true accepts, false turns down." }
    })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let line = |a: &&Act| {
        let named = |label: &str, list: &[&str]| if list.is_empty() { String::new() } else { format!(" {label} `{}`.", list.join("`, `")) };
        format!("- `{}`: {}{}{}{}", a.name, a.does, named("Needs", a.needs), named("Takes", a.may), if a.asks { " The user approves it on a card." } else { "" })
    };
    let all = all_props();
    let mut props =
        Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() })), ("by".to_string(), all["by"].clone())]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let about =
        "Changes the people, rooms, tasks and plan of the house. Everything goes by id: read the ids first. Limited people can only complete tasks and set their own alarm.";
    let mut edit = json!({ "name": EDIT, "description": format!("{about}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let read = |name: &str, about: &str, props: Value| json!({ "name": name, "description": about, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, &[]) });
    vec![
        read(
            HOME,
            "The people, rooms and chores of the house, with their ids. A task has how clean it is (0 to 100), the last day it was done, the day it is due, who may do it and whose turn it is. Also the effort a week needs (`need`), what all people can do (`have`) and what is missing (`short`).",
            json!({ "find": { "type": "string", "description": "Only tasks with this text in their name." }, "room": id("Only tasks of this room."), "member": id("Only tasks this person may do now.") }),
        ),
        read(
            SCHEDULE,
            "The plan of one day: lines still to do with their `row` ids, what was done, and points done of all points. `text` is the same list as a message to send. The plan covers seven days from today; earlier days have only what was done.",
            json!({ "day": day("Without it, today."), "member": id("Whose day. Without it, the person who uses the screen now."), "all": { "type": "boolean", "description": "Everyone's day." } }),
        ),
        read(
            HISTORY,
            "Who did what and when, the newest first (at most 200), the ranking by points, and what limited people did that waits for a check.",
            json!({ "from": day("First day. Without it, 30 days ago."), "until": day("Last day. Without it, today."), "member": id("Only this person."),
                "span": { "type": "string", "enum": ["week", "month", "year", "all"], "description": "For the ranking. Without it, this week." } }),
        ),
        edit,
    ]
}

// ---------- reading ----------

fn week_names(days: &Option<Vec<usize>>) -> Option<Vec<&'static str>> {
    days.as_ref().map(|d| d.iter().filter_map(|n| WEEK.get(*n).copied()).collect())
}

fn task_row(h: &House, t: &Task) -> Value {
    let v = h.task_json(t, None);
    let mut row = Map::new();
    for k in [
        "id",
        "room",
        "name",
        "type",
        "every",
        "unit",
        "due",
        "effort",
        "memo",
        "able",
        "rotate",
        "turn",
        "must",
        "months",
        "paused",
        "last_day",
        "clean",
        "late",
        "wait",
        "done_today",
    ] {
        if !matches!(&v[k], Value::Null | Value::Bool(false)) && v[k] != "" {
            row.insert(k.into(), v[k].clone());
        }
    }
    row.insert("due".into(), json!(t.due_day().filter(|_| !t.paused(h.today)).map(|d| d.to_string())));
    if t.days.is_some() {
        row.insert("days".into(), json!(week_names(&t.days)));
    }
    Value::Object(row)
}

fn home(d: &Desk, args: &Value) -> Rpc {
    let h = d.house()?;
    known(&h, args)?;
    let find = s(args, "find").to_lowercase();
    let (room, member) = (int(&args["room"]), int(&args["member"]));
    let shown = |t: &&Task| t.name.to_lowercase().contains(&find) && room.is_none_or(|id| t.room == id) && member.is_none_or(|id| h.may(t, id));
    let tasks: Vec<Value> = h.tasks.iter().filter(shown).map(|t| task_row(&h, t)).collect();
    let people = h.members.iter().map(|m| {
        let mut v = h.member_json(m);
        if m.photo.len() > 10 {
            v["photo"] = json!("picture");
        }
        v
    });
    let (need, have) = (h.need(), h.have());
    let result = json!({ "today": h.today.to_string(), "using_now": d.me(&h)?, "members": people.collect::<Vec<_>>(), "rooms": h.rooms.iter().map(|r| h.room_json(r)).collect::<Vec<_>>(),
        "tasks": tasks, "need": need, "have": have, "short": (need - have).max(0), "least_a_day": h.floor() });
    done(format!("{} people, {} rooms, {} tasks. `able` empty means anyone.", h.members.len(), h.rooms.len(), tasks.len()), result)
}

fn plan_of_day(d: &Desk, args: &Value) -> Rpc {
    let h = d.house()?;
    known(&h, args)?;
    let me = d.me(&h)?;
    let other = args["all"] == json!(true) || int(&args["member"]).is_some_and(|id| Some(id) != me);
    if other && me.and_then(|id| h.member(id)).is_some_and(|m| m.limited) {
        return Err(tell("The person who uses the screen now is limited and sees only their own day."));
    }
    let mut v = schedule::day(d, args)?;
    let name = |id: &Value| int(id).and_then(|id| h.member(id)).map(|m| m.name.clone());
    for row in v["rows"].as_array_mut().into_iter().flatten() {
        let task = int(&row["task"]).and_then(|id| h.task(id));
        row["row"] = row["id"].take();
        row["name"] = json!(task.map(|t| &t.name));
        row["room"] = json!(task.and_then(|t| h.room(t.room)).map(|r| &r.name));
        row["effort"] = json!(task.map(|t| t.effort));
        row["member_name"] = json!(name(&row["member"]));
        if let Some(r) = row.as_object_mut() {
            r.remove("id");
        }
    }
    if let Some(all) = v.as_object_mut() {
        all.remove("taken");
    }
    v["text"] = schedule::text(d, args)?["text"].take();
    done(format!("{}: {} left, {} done.", v["day"].as_str().unwrap_or_default(), v["rows"].as_array().map_or(0, Vec::len), v["did"].as_array().map_or(0, Vec::len)), v)
}

fn history(d: &Desk, args: &Value) -> Rpc {
    let h = d.house()?;
    known(&h, args)?;
    let read = |key: &str, or| match s(args, key).as_str() {
        "" => Ok(or),
        text => read_day(text).ok_or_else(|| tell(format!("`{key}` must be a day written YYYY-MM-DD"))),
    };
    let (from, until) = (read("from", plus(h.today, -30))?, read("until", h.today)?);
    let list = log::between(d, start_of(from), start_of(plus(until, 1)), int(&args["member"]), RECORDS)?;
    let (records, waiting): (Vec<Value>, Vec<Value>) = list.into_iter().partition(|r| r["waiting"] == json!(false));
    let span = Some(s(args, "span")).filter(|x| !x.is_empty()).unwrap_or_else(|| "week".into());
    let mut board = log::board(d, &json!({ "span": span }))?["rows"].take();
    for row in board.as_array_mut().into_iter().flatten() {
        row["name"] = json!(int(&row["member"]).and_then(|id| h.member(id)).map(|m| &m.name));
    }
    let result = json!({ "from": from.to_string(), "until": until.to_string(), "records": records, "waiting": waiting, "ranking": { "span": span, "rows": board } });
    done(format!("{} records, {} waiting for a check.", records.len(), waiting.len()), result)
}

// ---------- changing ----------

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    method: &'static str,
    args: Value,
    said: String,
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Everything named by an id has to be there.
fn known(h: &House, args: &Value) -> Out<()> {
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
    ask("task", &|id| h.task(id).is_some(), HOME)
}

/// A task as the screen sends it: weekdays by number, and nothing chosen as nothing.
fn screen_task(v: &Value) -> Out<Value> {
    let mut t = v.clone();
    if let Some(days) = v["days"].as_array() {
        let days = days.iter().map(|d| WEEK.iter().position(|w| Some(*w) == d.as_str())).collect::<Option<Vec<usize>>>();
        t["days"] = json!(days.ok_or_else(|| tell(format!("`days` must be of: {}", WEEK.join(", "))))?);
    }
    for key in ["days", "months"] {
        if t[key].as_array().is_some_and(Vec::is_empty) {
            t[key] = Value::Null;
        }
    }
    Ok(t)
}

fn screen_tasks(v: &Value) -> Out<Vec<Value>> {
    let tasks = v.as_array().cloned().unwrap_or_default();
    if tasks.len() > MOST {
        return Err(tell(format!("`tasks` must hold 1 to {MOST} tasks")));
    }
    tasks.iter().map(screen_task).collect()
}

fn patched(h: &House, t: &Task, change: &Value) -> Out<Value> {
    let mut v = h.task_json(t, None);
    for k in ["state", "turn"] {
        v[k] = Value::Null;
    }
    if t.kind() == Type::Demand && change["every"].is_number() {
        return Err(tell("The type of a task cannot change. Add a new task instead."));
    }
    for (k, x) in screen_task(change)?.as_object().into_iter().flatten().filter(|(k, _)| *k != "room") {
        v[k] = x.clone();
    }
    v["follow"] = json!(v["members"].as_array().is_none_or(Vec::is_empty));
    Ok(json!({ "id": t.id, "room": change["room"], "task": v }))
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan(d: &Desk, args: &Value, lang: &str) -> Out<(&'static Act, Plan)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    if let Some(missing) = act.needs.iter().find(|k| args[**k].is_null()) {
        return Err(tell(format!("`{name}` needs `{missing}`. Nothing was changed.")));
    }
    let h = d.house()?;
    known(&h, args)?;
    let say = |key: &str| d.env.texts.t(lang, &format!("approve.{key}"), &[]);
    let row = |key: &str, value: String| (say(key), value);
    let plain = |method: &'static str, args: Value, said: String| Plan { title: String::new(), rows: vec![], stamp: String::new(), method, args, said };
    let (member, room, task) = (int(&args["member"]).and_then(|id| h.member(id)), int(&args["room"]).and_then(|id| h.room(id)), int(&args["task"]).and_then(|id| h.task(id)));
    let lines = schedule::lines(d.c)?;
    let line = int(&args["row"]).and_then(|id| lines.iter().find(|l| l.id == id));
    let need_line = || line.ok_or_else(|| tell(format!("No line {} in the plan. Read {SCHEDULE} again. Nothing was changed.", args["row"])));
    let gone = || tell("Nothing to change was found.");
    let at = Some(s(args, "at")).filter(|t| !t.is_empty());
    if at.as_deref().is_some_and(|t| read_clock(t).is_none()) {
        return Err(tell("`at` must be a time written HH:MM, or an empty text. Nothing was changed."));
    }
    if act.asks && !h.members.is_empty() {
        let who = d.free(&h)?;
        if act.name == "delete_member" && !who.leader {
            return Err(user("error.leader_only"));
        }
        if act.name == "delete_member" && member.is_some_and(|m| m.leader) {
            return Err(user("error.leader_stays"));
        }
    }
    let records = [row("kept", say("kept_records"))];
    let plan = match act.name {
        "add_member" => plain("member.add", args.clone(), format!("{} was added.", s(args, "name"))),
        "update_member" => {
            let mut v = h.member_json(member.ok_or_else(gone)?);
            v["limited"] = json!(member.is_some_and(|m| m.limited));
            v["rev"] = Value::Null;
            for k in ["name", "limited", "hint", "photo"].iter().filter(|k| !args[**k].is_null()) {
                v[*k] = args[*k].clone();
            }
            plain("member.update", v, "Saved.".into())
        }
        "set_points" => plain("set_points", args.clone(), "Saved. The plan was made again from today.".into()),
        "set_alarm" => plain("member.alarm", json!({ "id": args["member"], "alarm": at }), "Saved. Notices show only while the app runs.".into()),
        "add_room" => {
            let name = Some(s(args, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| d.env.texts.t(&d.env.lang, &format!("kind.{}", s(args, "kind")), &[]));
            plain(
                "room.add",
                json!({ "kind": args["kind"], "name": name, "members": args["members"], "tasks": screen_tasks(&args["tasks"])? }),
                format!("The room {name} was made."),
            )
        }
        "copy_room" => plain("room.copy", json!({ "from": args["room"], "name": args["name"] }), "The room was copied.".into()),
        "update_room" => {
            let mut v = h.room_json(room.ok_or_else(gone)?);
            v["rev"] = Value::Null;
            for k in ["kind", "name", "members"].iter().filter(|k| !args[**k].is_null()) {
                v[*k] = args[*k].clone();
            }
            plain("room.update", v, "Saved.".into())
        }
        "add_tasks" => {
            let tasks = screen_tasks(&args["tasks"])?;
            let said = format!("{} tasks were added.", tasks.len());
            plain("task.add", json!({ "room": args["room"], "tasks": tasks }), said)
        }
        "update_task" => plain("task.update", patched(&h, task.ok_or_else(gone)?, &args["change"])?, "Saved.".into()),
        "complete" => plain("done", json!({ "task": args["task"], "day": args["day"], "again": args["again"] }), "Marked done.".into()),
        "assign" if args["row"].is_null() => {
            if task.is_none() {
                return Err(tell("`assign` needs `task` or `row`. Nothing was changed."));
            }
            let day = if args["day"].is_null() { json!(h.today.to_string()) } else { args["day"].clone() };
            plain("plan.add", json!({ "day": day, "member": args["member"], "tasks": [args["task"]] }), "It is in the plan and pinned.".into())
        }
        "assign" => {
            let l = need_line()?;
            let day = Some(s(args, "day")).filter(|x| !x.is_empty()).unwrap_or_else(|| l.day.to_string());
            if read_day(&day).is_none_or(|x| !schedule::in_reach(d, x)) {
                return Err(tell("`day` must be one of the seven days from today. Nothing was changed."));
            }
            let moves = json!([{ "row": l.id, "task": l.task, "member": l.member, "day": l.day.to_string(), "to": args["member"], "to_day": day }]);
            plain("tell.apply", json!({ "moves": moves, "dones": [] }), "The line was moved and pinned.".into())
        }
        "unassign" => plain("plan.remove", json!({ "id": need_line()?.id }), "Taken off that day.".into()),
        "pin" => plain("plan.pin", json!({ "id": need_line()?.id, "pinned": args["pinned"] }), "Saved.".into()),
        "remind" => plain("plan.remind", json!({ "id": need_line()?.id, "at": at }), "Saved. Notices show only while the app runs.".into()),
        "switch_member" => plain("view.set", json!({ "me": args["member"] }), "The screen now belongs to that person.".into()),
        "load_sample" => plain("sample.load", json!({}), "A made-up family was added.".into()),
        "review" | "delete_record" => {
            let r = done::record(d, int(&args["record"]))?.ok_or_else(|| tell(format!("No record {}. Nothing was changed.", args["record"])))?;
            let review = act.name == "review";
            if review && !r.waiting {
                return Err(tell("That record is not waiting for a check. Nothing was changed."));
            }
            let ok = args["ok"].as_bool().unwrap_or(false);
            let title = if !review {
                "delete_record"
            } else if ok {
                "review_yes"
            } else {
                "review_no"
            };
            Plan {
                title: say(title),
                rows: vec![row("task", r.task_name.clone()), row("who", r.member_name.clone()), row("day", day_of(r.at).to_string()), row("points", r.points.to_string())],
                stamp: stamp(&(r.id, r.at, r.points, r.waiting, r.member, ok)),
                method: if review { "review" } else { "record.delete" },
                args: json!({ "record": r.id, "id": r.id, "ok": ok }),
                said: if !review {
                    "The record was removed."
                } else if ok {
                    "Accepted."
                } else {
                    "Turned down. The task is left to do."
                }
                .into(),
            }
        }
        "replan" => Plan {
            title: say("replan"),
            rows: vec![(d.env.texts.t(lang, "tab.day", &[]), say("moves"))],
            stamp: stamp(&lines),
            method: "plan.replan",
            args: json!({}),
            said: "The plan was made again from today.".into(),
        },
        "delete_task" => {
            let t = task.ok_or_else(gone)?;
            let planned: Vec<i64> = lines.iter().filter(|l| l.task == t.id).map(|l| l.id).collect();
            let place = h.room(t.room).map(|r| r.name.clone()).unwrap_or_default();
            let rows = [row("task", t.name.clone()), row("room", place), row("plan", planned.len().to_string())];
            Plan {
                title: say("delete_task"),
                rows: rows.into_iter().chain(records).collect(),
                stamp: stamp(&(t.id, t.rev, planned)),
                method: "task.delete",
                args: json!({ "id": t.id }),
                said: "The task was removed.".into(),
            }
        }
        "delete_room" => {
            let r = room.ok_or_else(gone)?;
            let tasks: Vec<(i64, i64)> = h.tasks.iter().filter(|t| t.room == r.id).map(|t| (t.id, t.rev)).collect();
            let planned: Vec<i64> = lines.iter().filter(|l| tasks.iter().any(|t| t.0 == l.task)).map(|l| l.id).collect();
            let rows = [row("room", r.name.clone()), row("tasks", tasks.len().to_string()), row("plan", planned.len().to_string())];
            Plan {
                title: say("delete_room"),
                rows: rows.into_iter().chain(records).collect(),
                stamp: stamp(&(r.id, r.rev, tasks, planned)),
                method: "room.delete",
                args: json!({ "id": r.id }),
                said: "The room was removed.".into(),
            }
        }
        "delete_member" => {
            let m = member.ok_or_else(gone)?;
            let planned: Vec<i64> = lines.iter().filter(|l| l.member == m.id).map(|l| l.id).collect();
            let waits: Vec<i64> = h.tasks.iter().filter_map(|t| t.wait.as_ref()).filter(|w| w.member == m.id).map(|w| w.record).collect();
            let rows = [row("member", m.name.clone()), row("plan", planned.len().to_string()), row("waiting", waits.len().to_string())];
            Plan {
                title: say("delete_member"),
                rows: rows.into_iter().chain(records).collect(),
                stamp: stamp(&(m.id, m.rev, planned, waits)),
                method: "member.delete",
                args: json!({ "id": m.id }),
                said: "The person was removed.".into(),
            }
        }
        _ => {
            let n = sample::count(d)?;
            if n == [0; 4] {
                return Err(tell("There is no sample to remove."));
            }
            let rows = ["member", "room", "task", "records"].iter().zip(n).map(|(key, n)| row(key, n.to_string())).collect();
            Plan { title: say("clear_sample"), rows, stamp: stamp(&n), method: "sample.clear", args: json!({}), said: "The sample was removed.".into() }
        }
    };
    Ok((act, plan))
}

fn work(d: &Desk, plan: Plan) -> Rpc {
    if plan.method == "set_points" {
        let points = plan.args["points"].as_array().filter(|p| p.len() == 7).ok_or_else(|| tell("`points` must hold seven numbers, from Monday to Sunday"))?;
        for (weekday, n) in points.iter().enumerate() {
            app::change(d, "member.points", &json!({ "id": plan.args["member"], "weekday": weekday, "points": n }))?;
        }
        schedule::catch_up(d)?;
        return done(plan.said, json!({}));
    }
    let result = app::change(d, plan.method, &plan.args)?;
    if result["again"] == json!(true) {
        return done(
            format!("Nothing was changed: it was done on {} already. Ask the user, then call again with `again`: true.", result["day"].as_str().unwrap_or_default()),
            result,
        );
    }
    if result["skipped"].as_i64().is_some_and(|n| n > 0) {
        return Err(tell("The plan changed in between. Read it again. Nothing was changed."));
    }
    let said = if result["wait"] == json!(true) { "Written down. It is finished after someone else accepts it.".into() } else { plan.said };
    done(said, result)
}

pub fn call(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let by = int(&args["by"]);
    let out = match name {
        HOME => app.read(None, |d| home(d, args)),
        SCHEDULE => app.read(None, |d| plan_of_day(d, args)),
        HISTORY => app.read(None, |d| history(d, args)),
        EDIT => app.write(by, |d| {
            let (act, plan) = plan(d, args, &d.env.lang)?;
            if act.asks && outside {
                return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
            }
            if act.asks && given != Some(&json!(plan.stamp)) {
                return Err(tell(if given.is_some() {
                    "What this would change is different now from what the user approved, so nothing was done. Call it again to show a new card."
                } else {
                    "This needs the user's approval on a card in the app. Nothing was done."
                }));
            }
            work(d, plan)
        }),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    out.map_err(|e| plain_error(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let out = app.read(int(&args["by"]), |d| {
        let (_, plan) = plan(d, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    });
    out.map_err(|e| plain_error(app, e))
}

/// The screen gets the key of a message, the assistant gets the message.
fn plain_error(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { Fault(e.0, format!("{} Nothing was changed.", app.env().texts.t("en", &e.1, &[]))) } else { e }
}
