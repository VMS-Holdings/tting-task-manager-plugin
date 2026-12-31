//! What each action of the tools does. The card and the work are one plan, made again when it runs: when what it would touch is
//! no longer what the card showed, nothing happens.
use crate::answers::{member_row, only, task_row, view};
use crate::app;
use crate::done;
use crate::house::{Desk, House, Member, Room, Task, Type};
use crate::rpc::{Fault, Out, Rpc, int, s, user};
use crate::sample;
use crate::schedule::{self, Line};
use crate::time::{day_of, read_clock, read_day};
use crate::tools::{EDIT_MEMBER, EDIT_RECORD, EDIT_ROOM, EDIT_SCHEDULE, EDIT_TASK, SAMPLE, SCHEDULE, SETTINGS, WEEK, done as answer, tell};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Names on a card before the rest is only counted.
const NAMED: usize = 5;

pub struct Plan {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    method: &'static str,
    args: Value,
    said: String,
    /// What the changed fields were, for the answer.
    before: Value,
}

fn plain(method: &'static str, args: Value, said: impl Into<String>) -> Plan {
    Plan { title: String::new(), rows: vec![], stamp: String::new(), method, args, said: said.into(), before: Value::Null }
}

impl Plan {
    fn was(mut self, before: Value) -> Self {
        self.before = before;
        self
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn gone() -> Fault {
    tell("Nothing to change was found. Nothing was changed.")
}

/// One call: the house as it is now, what was asked, and the language of the card.
struct Case<'a> {
    d: &'a Desk<'a>,
    h: House,
    args: &'a Value,
    lang: &'a str,
}

impl Case<'_> {
    fn say(&self, key: &str) -> String {
        self.d.env.texts.t(self.lang, &format!("approve.{key}"), &[])
    }

    fn row(&self, key: &str, value: impl ToString) -> (String, String) {
        (self.say(key), value.to_string())
    }

    fn kept(&self) -> (String, String) {
        self.row("kept", self.say("kept_records"))
    }

    fn names<'b>(&self, all: impl ExactSizeIterator<Item = &'b str>) -> String {
        let n = all.len();
        let mut lines: Vec<String> = all.take(NAMED).map(String::from).collect();
        if n > NAMED {
            lines.push(self.d.env.texts.t(self.lang, "approve.more", &[("n", (n - NAMED).to_string())]));
        }
        format!("{n}\n{}", lines.join("\n")).trim().into()
    }

    fn member(&self) -> Out<&Member> {
        int(&self.args["member"]).and_then(|id| self.h.member(id)).ok_or_else(gone)
    }

    fn room(&self) -> Out<&Room> {
        int(&self.args["room"]).and_then(|id| self.h.room(id)).ok_or_else(gone)
    }

    fn task(&self) -> Out<&Task> {
        int(&self.args["task"]).and_then(|id| self.h.task(id)).ok_or_else(gone)
    }

    fn line(&self) -> Out<Line> {
        let id = int(&self.args["row"]);
        schedule::lines(self.d.c)?.into_iter().find(|l| Some(l.id) == id).ok_or_else(|| tell(format!("No line {} in the plan. Read {SCHEDULE} again. Nothing was changed.", self.args["row"])))
    }

    /// Lines of the plan that go with what is removed.
    fn planned(&self, goes: impl Fn(&Line) -> bool) -> Out<Vec<i64>> {
        Ok(schedule::lines(self.d.c)?.iter().filter(|l| goes(l)).map(|l| l.id).collect())
    }

    /// `HH:MM`, or nothing when an empty text takes the time away.
    fn clock(&self) -> Out<Option<String>> {
        let at = Some(s(self.args, "at")).filter(|t| !t.is_empty());
        if at.as_deref().is_some_and(|t| read_clock(t).is_none()) { Err(tell("`at` must be a time written HH:MM, or an empty text. Nothing was changed.")) } else { Ok(at) }
    }

    /// The fields that are given, over what is there.
    fn over(&self, mut there: Value, keys: &[&str]) -> Value {
        there["rev"] = Value::Null;
        for k in keys.iter().filter(|k| !self.args[**k].is_null()) {
            there[*k] = self.args[*k].clone();
        }
        there
    }

    /// The given ones of `keys`, as they are in `row` now.
    fn old(&self, row: &Value, keys: &[&str]) -> Out<Value> {
        let given: Vec<&str> = keys.iter().filter(|k| !self.args[**k].is_null()).copied().collect();
        if given.is_empty() { Err(tell(format!("Give at least one of: {}. Nothing was changed.", keys.join(", ")))) } else { Ok(only(row, &given)) }
    }

    fn of_members(&self, action: &str) -> Out<Plan> {
        let a = self.args;
        if action == "add" {
            return Ok(plain("member.add", a.clone(), format!("{} was added.", s(a, "name"))));
        }
        let m = self.member()?;
        let row = member_row(&self.h, m.id);
        Ok(match action {
            "update" => {
                let keys = ["name", "limited", "hint", "photo"];
                let mut there = self.h.member_json(m);
                there["limited"] = json!(m.limited);
                plain("member.update", self.over(there, &keys), "Saved.").was(self.old(&row, &keys)?)
            }
            "set_points" => plain("member.points", a.clone(), "Saved. The plan was made again from today.").was(only(&row, &["points"])),
            "set_alarm" => plain("member.alarm", json!({ "id": m.id, "alarm": self.clock()? }), "Saved. Notices show only while the app runs.").was(json!({ "at": m.alarm })),
            _ => {
                let planned = self.planned(|l| l.member == m.id)?;
                let waits: Vec<i64> = self.h.tasks.iter().filter_map(|t| t.wait.as_ref()).filter(|w| w.member == m.id).map(|w| w.record).collect();
                Plan {
                    title: self.say("delete_member"),
                    rows: vec![self.row("member", &m.name), self.row("plan", planned.len()), self.row("waiting", waits.len()), self.kept()],
                    stamp: stamp(&(m.id, m.rev, planned, waits)),
                    ..plain("member.delete", json!({ "id": m.id }), "The person was removed.")
                }
            }
        })
    }

    fn of_rooms(&self, action: &str) -> Out<Plan> {
        let a = self.args;
        if action == "add" {
            let name = Some(s(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| self.d.env.texts.t(&self.d.env.lang, &format!("kind.{}", s(a, "kind")), &[]));
            return Ok(plain("room.add", json!({ "kind": a["kind"], "name": name, "members": a["members"] }), format!("The room {name} was made. It has no tasks yet.")));
        }
        let r = self.room()?;
        let row = self.h.room_json(r);
        Ok(match action {
            "copy" => plain("room.copy", json!({ "from": r.id, "name": a["name"] }), "The room was copied."),
            "update" => {
                let keys = ["kind", "name", "members"];
                let before = self.old(&row, &keys)?;
                plain("room.update", self.over(row, &keys), "Saved.").was(before)
            }
            _ => {
                let tasks: Vec<&Task> = self.h.tasks.iter().filter(|t| t.room == r.id).collect();
                let planned = self.planned(|l| tasks.iter().any(|t| t.id == l.task))?;
                Plan {
                    title: self.say("delete_room"),
                    rows: vec![self.row("room", &r.name), self.row("tasks", self.names(tasks.iter().map(|t| t.name.as_str()))), self.row("plan", planned.len()), self.kept()],
                    stamp: stamp(&(r.id, r.rev, tasks.iter().map(|t| (t.id, t.rev)).collect::<Vec<_>>(), planned)),
                    ..plain("room.delete", json!({ "id": r.id }), "The room was removed.")
                }
            }
        })
    }

    fn of_tasks(&self, action: &str) -> Out<Plan> {
        let a = self.args;
        if action == "add" {
            let given = a["tasks"].as_array().into_iter().flatten();
            for (i, t) in given.clone().enumerate() {
                let kind = match t["type"].as_str() {
                    Some("once") => Type::Once,
                    Some("demand") => Type::Demand,
                    _ => Type::Repeat,
                };
                self.fits(kind, t["rotate"] == json!(true), t, &format!("tasks[{i}]."))?;
            }
            let tasks: Vec<Value> = given.map(screen_task).collect();
            let said = format!("{} tasks were added.", tasks.len());
            return Ok(plain("task.add", json!({ "room": a["room"], "tasks": tasks }), said));
        }
        let t = self.task()?;
        if action == "update" {
            return self.patched(t);
        }
        let planned = self.planned(|l| l.task == t.id)?;
        let place = self.h.room(t.room).map(|r| r.name.as_str()).unwrap_or_default();
        Ok(Plan {
            title: self.say("delete_task"),
            rows: vec![self.row("task", &t.name), self.row("room", place), self.row("plan", planned.len()), self.kept()],
            stamp: stamp(&(t.id, t.rev, planned)),
            ..plain("task.delete", json!({ "id": t.id }), "The task was removed.")
        })
    }

    /// The screen leaves out what a type of task does not have. An assistant that sends it is told.
    fn fits(&self, kind: Type, rotates: bool, given: &Value, at: &str) -> Out<()> {
        let unfit = |k: &str| match k {
            "every" | "unit" | "state" | "rotate" | "turn" | "days" | "months" => kind != Type::Repeat,
            "due" => kind != Type::Once,
            "must" => kind == Type::Demand,
            _ => false,
        };
        let sent = given.as_object().into_iter().flatten().filter(|(_, x)| !x.is_null());
        if let Some((k, _)) = sent.into_iter().find(|(k, _)| unfit(k)) {
            return Err(tell(format!("`{at}{k}` is not for a task of type `{}`, and the type of a task cannot change later. Nothing was changed.", kind.name())));
        }
        let turn = &given["turn"];
        if !turn.is_null() && (!rotates || int(turn).and_then(|id| self.h.member(id)).is_none()) {
            return Err(tell(format!("`{at}turn` must be the id of a person, for a task with `rotate`. Nothing was changed.")));
        }
        Ok(())
    }

    fn patched(&self, t: &Task) -> Out<Plan> {
        let change = self.args["change"].as_object().filter(|c| !c.is_empty()).ok_or_else(|| tell("`change` is empty. Nothing was changed."))?;
        self.fits(t.kind(), change.get("rotate").map_or(t.rotate, |on| *on == json!(true)), &self.args["change"], "change.")?;
        let mut v = self.h.task_json(t, None);
        let row = task_row(&self.h, t);
        let was = |k: &String| match k.as_str() {
            "state" => v[k].clone(),
            "members" | "days" | "months" if row[k].is_null() => json!([]),
            "rotate" | "must" => json!(row[k] == json!(true)),
            _ => row[k].clone(),
        };
        let before: Map<String, Value> = change.keys().map(|k| (k.clone(), was(k))).collect();
        for k in ["state", "turn"] {
            v[k] = Value::Null;
        }
        for (k, x) in screen_task(&self.args["change"]).as_object().into_iter().flatten().filter(|(k, _)| *k != "room") {
            v[k] = x.clone();
        }
        v["follow"] = json!(v["members"].as_array().is_none_or(Vec::is_empty));
        Ok(plain("task.update", json!({ "id": t.id, "room": change.get("room"), "task": v }), "Saved.").was(before.into()))
    }

    fn of_schedule(&self, action: &str) -> Out<Plan> {
        let a = self.args;
        if action == "replan" {
            let lines = schedule::lines(self.d.c)?;
            return Ok(Plan {
                title: self.say("replan"),
                rows: vec![(self.d.env.texts.t(self.lang, "tab.day", &[]), self.say("moves"))],
                stamp: stamp(&lines),
                ..plain("plan.replan", json!({}), "The plan was made again from today.")
            });
        }
        if action == "assign" && a["row"].is_null() {
            let t = self.task().map_err(|_| tell("`assign` needs `task` or `row`. Nothing was changed."))?;
            let day = Some(s(a, "day")).filter(|x| !x.is_empty()).unwrap_or_else(|| self.h.today.to_string());
            let had = schedule::lines(self.d.c)?.into_iter().find(|l| l.task == t.id && l.day.to_string() == day);
            return Ok(plain("plan.add", json!({ "day": day, "member": a["member"], "tasks": [t.id] }), "It is in the plan and pinned.").was(had.as_ref().map_or(Value::Null, schedule::line_json)));
        }
        let l = self.line()?;
        let before = schedule::line_json(&l);
        Ok(match action {
            "assign" => {
                if !a["task"].is_null() {
                    return Err(tell("Give `task` or `row`, not both. Nothing was changed."));
                }
                let day = Some(s(a, "day")).filter(|x| !x.is_empty()).unwrap_or_else(|| l.day.to_string());
                if read_day(&day).is_none_or(|x| !schedule::in_reach(self.d, x)) {
                    return Err(tell("`day` must be one of the seven days from today. Nothing was changed."));
                }
                let moves = json!([{ "row": l.id, "task": l.task, "member": l.member, "day": l.day.to_string(), "to": a["member"], "to_day": day }]);
                plain("tell.apply", json!({ "moves": moves, "dones": [] }), "The line was moved and pinned.").was(before)
            }
            "unassign" => plain("plan.remove", json!({ "id": l.id }), "Taken off that day.").was(before),
            "pin" => plain("plan.pin", json!({ "id": l.id, "pinned": a["pinned"] }), "Saved.").was(only(&before, &["pinned"])),
            _ => plain("plan.remind", json!({ "id": l.id, "at": self.clock()? }), "Saved. Notices show only while the app runs.").was(json!({ "at": l.remind, "pinned": l.pinned })),
        })
    }

    fn of_records(&self, action: &str) -> Out<Plan> {
        let a = self.args;
        if action == "complete" {
            return Ok(plain("done", json!({ "task": a["task"], "day": a["day"], "again": a["again"] }), "Marked done."));
        }
        let r = done::record(self.d, int(&a["record"]))?.ok_or_else(|| tell(format!("No record {}. Nothing was changed.", a["record"])))?;
        let rows = vec![self.row("task", &r.task_name), self.row("who", &r.member_name), self.row("day", day_of(r.at)), self.row("points", r.points)];
        if action == "delete" {
            return Ok(Plan {
                title: self.say("delete_record"),
                rows,
                stamp: stamp(&(r.id, r.at, r.points, r.waiting, r.member)),
                ..plain("record.delete", json!({ "id": r.id }), "The record was removed.")
            });
        }
        if !r.waiting {
            return Err(tell("That record is not waiting for a check. Nothing was changed."));
        }
        let ok = a["ok"].as_bool().unwrap_or(false);
        Ok(Plan {
            title: self.say(if ok { "review_yes" } else { "review_no" }),
            rows,
            stamp: stamp(&(r.id, r.at, r.points, r.member, ok)),
            ..plain("review", json!({ "record": r.id, "ok": ok }), if ok { "Accepted." } else { "Turned down. The task is left to do." })
        })
    }

    fn of_settings(&self, action: &str) -> Out<Plan> {
        let a = self.args;
        if action == "switch_member" {
            return Ok(plain("view.set", json!({ "me": a["member"] }), "The screen now belongs to that person.").was(json!({ "member": self.d.me(&self.h)? })));
        }
        let before = self.old(&view(self.d)?, &["only_mine", "everyone", "dirty_rooms_first", "task_order"])?;
        let mut set = Map::new();
        for (from, to) in [("only_mine", "mine"), ("everyone", "all"), ("dirty_rooms_first", "room_sort")] {
            if !a[from].is_null() {
                set.insert(to.into(), a[from].clone());
            }
        }
        if let Some(order) = a["task_order"].as_str() {
            set.insert("task_sort".into(), if order == "added" { Value::Null } else { json!(order) });
        }
        Ok(plain("view.set", set.into(), "The screen shows it this way now.").was(before))
    }

    fn of_sample(&self, action: &str) -> Out<Plan> {
        if action == "load" {
            return Ok(plain("sample.load", json!({}), "A made-up family was added."));
        }
        let n = sample::count(self.d)?;
        if n == [0; 4] {
            return Err(tell("There is no sample to remove."));
        }
        let rows = ["member", "room", "task", "records"].iter().zip(n).map(|(key, n)| self.row(key, n)).collect();
        Ok(Plan { title: self.say("clear_sample"), rows, stamp: stamp(&n), ..plain("sample.clear", json!({}), "The sample was removed.") })
    }
}

/// A task as the screen sends it: weekdays by number, and nothing chosen as nothing.
fn screen_task(v: &Value) -> Value {
    let mut t = v.clone();
    if let Some(days) = v["days"].as_array() {
        t["days"] = days.iter().filter_map(|d| WEEK.iter().position(|w| Some(*w) == d.as_str())).collect();
    }
    for key in ["days", "months"] {
        if t[key].as_array().is_some_and(Vec::is_empty) {
            t[key] = Value::Null;
        }
    }
    t
}

/// What an action would do now. `asks`: a person has to approve it. The card is in `lang`, the language the person reads.
pub fn plan(d: &Desk, (tool, action, asks): (&str, &str, bool), args: &Value, lang: &str) -> Out<Plan> {
    let case = Case { d, h: d.house()?, args, lang };
    if asks && !case.h.members.is_empty() {
        let who = d.free(&case.h)?;
        if (tool, action) == (EDIT_MEMBER, "delete") {
            if !who.leader {
                return Err(user("error.leader_only"));
            }
            if case.member()?.leader {
                return Err(user("error.leader_stays"));
            }
        }
    }
    match tool {
        EDIT_MEMBER => case.of_members(action),
        EDIT_ROOM => case.of_rooms(action),
        EDIT_TASK => case.of_tasks(action),
        EDIT_SCHEDULE => case.of_schedule(action),
        EDIT_RECORD => case.of_records(action),
        SETTINGS => case.of_settings(action),
        SAMPLE => case.of_sample(action),
        _ => Err(tell(format!("unknown tool: {tool}"))),
    }
}

pub fn work(d: &Desk, plan: Plan) -> Rpc {
    let mut out = if plan.method == "member.points" {
        for (weekday, n) in plan.args["points"].as_array().into_iter().flatten().enumerate() {
            app::change(d, plan.method, &json!({ "id": plan.args["member"], "weekday": weekday, "points": n }))?;
        }
        schedule::catch_up(d)?;
        json!({})
    } else {
        app::change(d, plan.method, &plan.args)?
    };
    if out["again"] == json!(true) {
        let day = out["day"].as_str().unwrap_or_default();
        return answer(format!("Nothing was changed: it was done on {day} already. Ask the user, then call again with `again`: true."), out);
    }
    if out["skipped"].as_i64().is_some_and(|n| n > 0) {
        return Err(tell("The plan changed in between. Read it again. Nothing was changed."));
    }
    if let Some(o) = out.as_object_mut() {
        ["undo", "n", "skipped"].iter().for_each(|k| drop(o.remove(*k)));
        if !plan.before.is_null() {
            o.insert("before".into(), plan.before);
        }
    }
    answer(if out["wait"] == json!(true) { "Written down. It is finished after someone else accepts it.".into() } else { plan.said }, out)
}
