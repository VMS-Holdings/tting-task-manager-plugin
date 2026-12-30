//! Saves the checked cards: all of them, or none.
use crate::cx::{Cx, How};
use crate::more::attempt;
use crate::store;
use plugin_kit::App;
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashMap;

const RECORDS: [&str; 3] = ["company", "contact", "deal"];
const MOST: usize = 100;
/// The answers that say why nothing was changed.
const REFUSED: [&str; 5] = ["dup", "bad", "clash", "missing", "gone"];

struct Saver<'a> {
    cx: &'a Cx,
    c: &'a Connection,
    batch: String,
    /// The record each card became, and its kind.
    ids: HashMap<String, (i64, String)>,
    changed: usize,
    made: Vec<i64>,
}

/// `paste.save`.
pub fn save(app: &App, args: &Value) -> Rpc {
    let items = args["items"].as_array().filter(|i| !i.is_empty() && i.len() <= MOST).ok_or(user("error.nothing"))?;
    let cx = Cx::new(app, How::Ai);
    attempt(app, |c| {
        let mut s = Saver { cx: &cx, c, batch: plugin_kit::unique(), ids: HashMap::new(), changed: 0, made: vec![] };
        let of = |kind: &'static str| items.iter().filter(move |x| x["what"] == kind);
        for item in RECORDS.iter().flat_map(|k| of(k)) {
            if let Some(no) = s.record(item)? {
                return Ok(Err(no));
            }
        }
        for item in RECORDS.iter().flat_map(|k| of(k)) {
            if let Some(no) = s.tie(item)? {
                return Ok(Err(no));
            }
        }
        let mut acts = vec![];
        for item in of("activity").chain(of("task")) {
            match s.activity(item)? {
                Ok(id) => acts.push(id),
                Err(no) => return Ok(Err(no)),
            }
        }
        // The deal is what the person will want to open.
        s.made.reverse();
        s.made.extend(acts);
        Ok(Ok(json!({ "n": s.changed, "batch": s.batch, "ids": s.made })))
    })
}

type Refused = Option<Value>;

impl Saver<'_> {
    /// Runs one change. A refusal names the card it is about.
    fn run(&self, item: &Value, method: &str, mut args: Value) -> Result<Result<Value, Value>, plugin_kit::rpc::Fault> {
        args["batch"] = json!(self.batch);
        let mut out = store::run(self.cx, self.c, method, &args)?;
        if REFUSED.iter().any(|k| !out[*k].is_null()) {
            out["ref"] = item["ref"].clone();
            return Ok(Err(out));
        }
        Ok(Ok(out))
    }

    fn values(item: &Value) -> Map<String, Value> {
        item["v"].as_object().cloned().unwrap_or_default()
    }

    /// The records the refs of a card stand for. One to a card that was left out is nothing.
    fn links(&self, item: &Value) -> Vec<&(i64, String)> {
        item["links"].as_array().into_iter().flatten().filter_map(|r| self.ids.get(r.as_str()?)).collect()
    }

    fn record(&mut self, item: &Value) -> Result<Refused, plugin_kit::rpc::Fault> {
        let kind = item["what"].as_str().unwrap_or_default();
        let mut v = Self::values(item);
        let id = if let Some(id) = item["id"].as_i64() {
            if !v.is_empty() && item["op"] != "tie" {
                match self.run(item, "rec.edit", json!({ "id": id, "set": v, "was": item["was"] }))? {
                    Ok(_) => self.changed += 1,
                    Err(no) => return Ok(Some(no)),
                }
            }
            id
        } else {
            v.retain(|_, x| !x.is_null());
            let ties: Vec<i64> = self.links(item).iter().filter(|l| l.1 != kind).map(|l| l.0).collect();
            let out = match self.run(item, "rec.add", json!({ "kind": kind, "v": v, "links": ties }))? {
                Ok(out) => out,
                Err(no) => return Ok(Some(no)),
            };
            let id = out["id"].as_i64().unwrap_or(0);
            self.changed += 1;
            self.made.push(id);
            id
        };
        self.ids.insert(item["ref"].as_str().unwrap_or_default().into(), (id, kind.into()));
        Ok(None)
    }

    fn tie(&self, item: &Value) -> Result<Refused, plugin_kit::rpc::Fault> {
        let Some((id, kind)) = self.ids.get(item["ref"].as_str().unwrap_or_default()) else { return Ok(None) };
        let to: Vec<i64> = self.links(item).iter().filter(|l| l.1 != *kind).map(|l| l.0).collect();
        if to.is_empty() {
            return Ok(None);
        }
        Ok(self.run(item, "link", json!({ "a": id, "b": to, "on": true }))?.err())
    }

    fn activity(&mut self, item: &Value) -> Result<Result<i64, Value>, plugin_kit::rpc::Fault> {
        let mut args = Value::Object(Self::values(item));
        let links = self.links(item);
        args["people"] = links.iter().filter(|l| l.1 == "contact" && args["type"] != "note" && item["what"] != "task").map(|l| l.0).collect();
        args["links"] = links.iter().map(|l| l.0).collect();
        if item["what"] == "task" {
            args["type"] = json!("task");
        }
        Ok(self.run(item, "act.add", args)?.map(|out| {
            self.changed += 1;
            out["id"].as_i64().unwrap_or(0)
        }))
    }
}
