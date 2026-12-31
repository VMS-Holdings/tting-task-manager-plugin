mod big;
mod changes;
mod lists;
mod rules;
mod sample;
mod stored;
mod undo;

use super::{How, Value, json};
use crate::app::local;
use crate::cx::{self, NOW};
use crate::tests::open;
use plugin_kit::App;
use std::sync::Arc;

/// The plugin on its own empty data, with a clock the test turns.
struct Desk(Arc<App>);

fn at(day: &str, time: &str) -> i64 {
    cx::moment(cx::day(day).unwrap(), cx::time(time).unwrap())
}

fn desk() -> Desk {
    clock("2026-12-30", "10:00");
    Desk(open("ko"))
}

fn clock(day: &str, time: &str) {
    NOW.set(Some(at(day, time)));
}

impl Desk {
    fn go(&self, method: &str, args: Value) -> Value {
        self.by(How::Person, method, args)
    }

    fn by(&self, how: How, method: &str, args: Value) -> Value {
        local(&self.0, how, method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
    }

    fn fails(&self, method: &str, args: Value) -> String {
        local(&self.0, How::Person, method, &args).unwrap_err().1
    }

    fn add(&self, kind: &str, v: Value) -> i64 {
        self.add_to(kind, v, &[])
    }

    fn add_to(&self, kind: &str, v: Value, links: &[i64]) -> i64 {
        id(&self.go("rec.add", json!({ "kind": kind, "v": v, "links": links })))
    }

    fn act(&self, kind: &str, more: Value, links: &[i64]) -> i64 {
        let mut args = more;
        (args["type"], args["links"]) = (json!(kind), json!(links));
        id(&self.go("act.add", args))
    }

    fn rec(&self, id: i64) -> Value {
        self.go("record", json!({ "id": id }))["rec"].clone()
    }

    fn act_of(&self, record: i64, act: i64) -> Value {
        let all = self.go("activities", json!({ "id": record }));
        all["rows"].as_array().unwrap().iter().find(|a| a["id"] == act).cloned().unwrap_or_default()
    }

    /// The `n`th stage of the board.
    fn stage(&self, n: usize) -> i64 {
        self.go("boot", json!({}))["stages"][n]["id"].as_i64().unwrap()
    }

    fn move_to(&self, deal: i64, stage: i64) -> Value {
        self.go("deal.move", json!({ "ids": [deal], "stage": stage, "fill": { "lost_reason": "x" } }))
    }

    fn undo(&self, change: &Value) -> Value {
        self.go("undo", json!({ "batch": change["batch"] }))
    }
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap_or_else(|| panic!("no id in {v}"))
}

fn names(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect()
}

const WON: usize = 5;
const LOST: usize = 6;
