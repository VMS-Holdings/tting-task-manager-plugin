use crate::app::App;
use crate::rpc::lock;
use crate::time::moment;
use chrono::NaiveDateTime;
use serde_json::{Value, json};
use std::sync::Arc;

mod ai;
mod numbers;
mod planning;
mod sampled;
mod stored;
mod tooled;
mod work;

fn at(app: &App, when: &str) {
    let t = NaiveDateTime::parse_from_str(when, "%Y-%m-%dT%H:%M").unwrap();
    *lock(&app.clock) = Some(moment(t.date(), t.time()));
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
}

fn error(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap()
}

/// Wednesday 2026-12-30, 11:00: Ana leads, Bo is a member, Cy is limited, and there is one room.
struct Home {
    app: Arc<App>,
    ana: i64,
    bo: i64,
    cy: i64,
    room: i64,
}

fn home() -> Home {
    let app = App::test("ko");
    at(&app, "2026-12-30T11:00");
    let ana = id(&call(&app, "start", json!({ "name": "Ana" })));
    let bo = id(&call(&app, "member.add", json!({ "name": "Bo" })));
    let cy = id(&call(&app, "member.add", json!({ "name": "Cy", "limited": true })));
    let room = id(&call(&app, "room.add", json!({ "kind": "kitchen", "name": "주방", "members": [], "tasks": [] })));
    Home { app, ana, bo, cy, room }
}

impl Home {
    fn call(&self, method: &str, args: Value) -> Value {
        call(&self.app, method, args)
    }

    fn error(&self, method: &str, args: Value) -> String {
        error(&self.app, method, args)
    }

    fn me(&self, id: i64) {
        self.call("view.set", json!({ "me": id }));
    }

    /// Every one of these comes with `effort` 1 unless `more` says otherwise.
    fn task(&self, name: &str, more: Value) -> i64 {
        let mut task = json!({ "name": name, "type": "repeat", "every": 1, "unit": "day", "effort": 1 });
        for (k, v) in more.as_object().unwrap() {
            task[k] = v.clone();
        }
        id(&self.call("task.add", json!({ "room": self.room, "task": task })))
    }

    fn get(&self, task: i64) -> Value {
        state(&self.app)["tasks"].as_array().unwrap().iter().find(|t| t["id"] == task).cloned().unwrap_or(Value::Null)
    }

    /// (task, member) of everyone's lines on a day.
    fn lines(&self, day: &str) -> Vec<(i64, i64)> {
        self.rows(day).iter().map(|r| (r["task"].as_i64().unwrap(), r["member"].as_i64().unwrap())).collect()
    }

    fn rows(&self, day: &str) -> Vec<Value> {
        self.call("day", json!({ "day": day, "all": true }))["rows"].as_array().unwrap().clone()
    }

    fn row(&self, day: &str, task: i64) -> Value {
        self.rows(day).into_iter().find(|r| r["task"] == task).unwrap_or(Value::Null)
    }
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}
