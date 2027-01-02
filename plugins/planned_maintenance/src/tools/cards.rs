//! What the person reads before something that cannot be taken back is done.
use super::{Work, n, names, tell};
use crate::app::App;
use crate::export::Words;
use crate::reader::all;
use crate::rpc::{Out, s};
use crate::store::clip;
use serde_json::{Value, json};

/// Jobs or parts made or changed at once from which on a person is asked.
const MANY: i64 = 20;

pub struct Card {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// What the work rests on, also where the card does not show it.
    pub seen: Value,
}

struct Draft<'a> {
    w: &'a Words,
    card: Card,
}

impl<'a> Draft<'a> {
    fn new(w: &'a Words, title: &str, seen: Value) -> Self {
        Draft { w, card: Card { title: w.t(title), rows: vec![], seen } }
    }

    fn row(mut self, label: &str, value: impl Into<String>) -> Self {
        let value = value.into();
        if !value.is_empty() {
            self.card.rows.push((self.w.t(label), value));
        }
        self
    }

    fn which(self, some: &[String]) -> Self {
        let count = if some.len() > 1 { some.len().to_string() } else { String::new() };
        let lines = names(self.w, some);
        self.row("card.which", lines).row("card.count", count)
    }

    /// The numbers that are not 0, one on each line.
    fn counts(self, label: &str, some: &[(&str, &Value)]) -> Self {
        let lines: Vec<String> = some.iter().filter(|(_, v)| n(v) > 0).map(|(key, v)| self.w.with(key, &[("n", v.to_string())])).collect();
        self.row(label, lines.join("\n"))
    }

    fn done(self) -> Out<Option<Card>> {
        Ok(Some(self.card))
    }
}

fn job_line(r: &Value, w: &Words) -> String {
    let ship = r["vessel_name"].as_str().map(String::from).unwrap_or_else(|| w.vessel(&r["vessel"]).text());
    [s(r, "name"), s(r, "component_name"), ship].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Each field that would change: `이름: 앞 → 뒤`.
fn changes(w: &Words, was: &Value, set: &Value) -> String {
    let show = |key: &str, v: &Value| if key == "max_moves" && v.is_null() { w.t("card.no_limit") } else { Some(w.value(key, v).text()).filter(|t| !t.is_empty()).unwrap_or("-".into()) };
    let label = |key: &str| w.t(&format!("change.{}", if key.starts_with("warn_") { "warn" } else { key }));
    let mut lines = vec![];
    for (key, now) in set.as_object().into_iter().flatten() {
        if key == "flags" {
            let flags = now.as_object().into_iter().flatten().filter(|(k, v)| was["flags"][k.as_str()] != **v);
            lines.extend(flags.map(|(k, v)| format!("{}: {} → {}", w.t(&format!("flag.{k}")), show(k, &was["flags"][k.as_str()]), show(k, v))));
        } else if was[key.as_str()] != *now {
            // The app takes 1,500 letters in one value.
            let short = |v: &Value| {
                let text = show(key, v);
                if text.chars().count() > 45 { format!("{}…", clip(&text, 44)) } else { text }
            };
            lines.push(format!("{}: {} → {}", label(key), short(&was[key.as_str()]), short(now)));
        }
    }
    lines.join("\n")
}

fn hours_or_day(w: &Words, hours: &Value, on: &Value) -> String {
    if hours.is_null() { on.as_str().unwrap_or("-").into() } else { w.hours(hours) }
}

/// Nothing when the call can be done without asking.
pub fn card(app: &App, tool: &str, act: &str, args: &Value, todo: &Work, w: &Words) -> Out<Option<Card>> {
    let get = |method: &str, id: &Value| app.call(method, &json!({ "id": id }));
    match (tool, act) {
        ("edit_settings", _) => {
            let set = &todo.args["set"];
            let now = app.call("state", &json!({}))?["settings"].take();
            let asks = (now["approve_moves"] != false && set["approve_moves"] == false) || set.get("max_moves").is_some_and(|m| *m != now["max_moves"]);
            if !asks {
                return Ok(None);
            }
            Draft::new(w, "card.save_settings", now.clone()).row("card.change", changes(w, &now, set)).done()
        }
        ("edit_definition", "update") => {
            let set = &todo.args["set"];
            let def = get("def.get", &todo.args["id"])?;
            let change = changes(w, &def, set);
            if def["fleet"] != true || n(&def["jobs"]) < 2 || change.is_empty() {
                return Ok(None);
            }
            let affects = w.with("card.affects", &[("vessels", def["vessels"].to_string()), ("jobs", def["jobs"].to_string())]);
            Draft::new(w, "card.save_def", json!([def["rev"], def["jobs"], set])).which(&[s(&def, "name")]).row("card.change", change).row("card.count", affects).done()
        }
        ("edit_definition", "apply") => {
            let makes = app.call("apply.preview", &todo.args)?;
            if n(&makes["jobs"]) + n(&makes["made"]) < MANY {
                return Ok(None);
            }
            let def = get("def.get", &args["id"])?;
            let on: Vec<String> = args["vessels"].as_array().into_iter().flatten().map(|v| w.vessel(&v["vessel"]).text()).collect();
            Draft::new(w, "card.apply", json!([def["rev"], makes, todo.args]))
                .which(&[s(&def, "name")])
                .row("col.vessel", names(w, &on))
                .counts("card.makes", &[("card.also_jobs", &makes["jobs"]), ("card.also_parts", &makes["made"])])
                .done()
        }
        ("edit_part", "copy") => {
            let makes = app.call("copy.preview", &todo.args)?;
            if n(&makes["jobs"]).max(n(&makes["parts"])) < MANY {
                return Ok(None);
            }
            let tree = all(app, "parts.tree", &json!({ "vessel": args["from"] }))?;
            let chosen = args["parts"].as_array().cloned().unwrap_or_default();
            let parts: Vec<String> = tree.iter().filter(|p| chosen.contains(&p["id"])).map(|p| s(p, "name")).collect();
            Draft::new(w, "card.copy", json!([makes, todo.args]))
                .which(&parts)
                .row("col.vessel", format!("{} → {}", w.vessel(&args["from"]).text(), w.vessel(&args["to"]).text()))
                .counts("card.makes", &[("card.also_parts", &makes["parts"]), ("card.also_jobs", &makes["jobs"])])
                .done()
        }
        ("edit_part", "spread_marks") => {
            let changed = get("flags.preview", &args["id"])?;
            if n(&changed["n"]) < MANY {
                return Ok(None);
            }
            let part = get("part.get", &args["id"])?;
            let flags = [("change.critical", &part["critical"]), ("change.class", &part["class"])].map(|(key, v)| format!("{}: {}", w.t(key), w.value("", v).text()));
            Draft::new(w, "card.flags", json!([part["rev"], changed]))
                .which(&[s(&part, "name")])
                .row("card.change", flags.join("\n"))
                .counts("card.count", &[("card.also_parts", &changed["n"])])
                .done()
        }
        ("edit_completion", "approve" | "send_back") => {
            let ids = args["ids"].as_array().cloned().unwrap_or_else(|| vec![args["id"].clone()]);
            let rows = ids.iter().map(|id| get("completion.get", id)).collect::<Out<Vec<Value>>>()?;
            if let Some(r) = rows.iter().find(|r| r["approval"] != "wait") {
                return Err(tell(format!("Record {} does not wait for approval.", r["id"])));
            }
            let ticked = |r: &Value| if r["checks"][1] == 0 { String::new() } else { format!(" · {} {}/{}", w.t("def.checklist"), r["checks"][0], r["checks"][1]) };
            let lines: Vec<String> = rows.iter().map(|r| format!("{} · {}{}", job_line(r, w), s(r, "done_on"), ticked(r))).collect();
            let title = if act == "approve" { "card.approve" } else { "card.back" };
            Draft::new(w, title, json!(rows)).which(&lines).row("card.reason", s(args, "reason")).done()
        }
        ("edit_move", "approve" | "refuse" | "set_other") => {
            let waiting = app.call("overview", &json!({}))?["moves"].take();
            let asked = waiting.as_array().into_iter().flatten().find(|m| m["id"] == args["id"]);
            let m = asked.ok_or_else(|| tell(format!("No new date with id {} waits for approval.", args["id"])))?;
            let line = [w.vessel(&m["vessel"]).text(), s(m, "component_name")].join(" · ");
            let title = match act {
                "approve" => "card.move_ok",
                "refuse" => "card.move_no",
                _ => "card.move_other",
            };
            let (on, hours) = if act == "set_other" { (&args["on"], &args["hours"]) } else { (&m["to_on"], &m["to_hours"]) };
            let was = hours_or_day(w, if hours.is_null() { &Value::Null } else { &m["from_hours"] }, &m["from_on"]);
            let to = hours_or_day(w, hours, on);
            Draft::new(w, title, m.clone()).which(&[format!("{} · {line}", s(m, "name"))]).row("card.to", format!("{was} → {to}")).row("card.reason", s(m, "reason")).done()
        }
        ("edit_completion", "undo") => {
            let r = get("completion.get", &args["id"])?;
            Draft::new(w, "card.undo_completion", r.clone()).which(&[job_line(&r, w)]).row("col.done_on", s(&r, "done_on")).row("col.memo", clip(&s(&r, "memo"), 300)).done()
        }
        (_, "delete") => delete(app, tool, args, w),
        ("sample", "clear") => {
            let has = app.call("sample.preview", &json!({}))?;
            if n(&has["vessels"]) + n(&has["added"]) == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let state = app.call("state", &json!({}))?;
            let ships: Vec<String> = state["vessels"].as_array().into_iter().flatten().filter(|v| v["sample"] == true).map(|v| s(v, "name")).collect();
            let own = if n(&has["added"]) > 0 { w.with("card.more", &[("n", has["added"].to_string())]) } else { String::new() };
            Draft::new(w, "card.clear_sample", json!([has, ships])).which(&ships).row("card.also", own).done()
        }
        _ => Ok(None),
    }
}

fn delete(app: &App, tool: &str, args: &Value, w: &Words) -> Out<Option<Card>> {
    let (what, id) = (tool.trim_start_matches("edit_"), &args["id"]);
    let get = |method: &str| app.call(method, &json!({ "id": id }));
    let gone = |what: &str| app.call("delete.preview", &json!({ "what": what, "id": id }));
    let within = |rows: Vec<Value>| rows.into_iter().find(|r| r["id"] == *id).ok_or_else(|| crate::rpc::user("error.gone"));
    match what {
        "vessel" => {
            let (v, also) = (get("vessel.get")?, gone("vessel")?);
            Draft::new(w, "card.delete_vessel", json!([v["rev"], also]))
                .which(&[s(&v, "name")])
                .counts("card.also", &[("card.also_parts", &also["parts"]), ("card.also_jobs", &also["jobs"]), ("card.also_history", &also["history"])])
                .done()
        }
        "part" | "definition" => {
            let part = what == "part";
            let (row, also) = if part { (get("part.get")?, gone("part")?) } else { (get("def.get")?, gone("def")?) };
            // The part itself is one of those counted.
            let below = json!(n(&also["parts"]) - 1);
            Draft::new(w, if part { "card.delete_part" } else { "card.delete_def" }, json!([row["rev"], also]))
                .which(&[s(&row, "name")])
                .row("col.vessel", w.vessel(&row["vessel"]).text())
                .counts("card.also", &[("card.also_parts", &below), ("card.also_jobs", &also["jobs"]), ("card.stays_history", &also["history"])])
                .done()
        }
        "job" => {
            let j = get("job.get")?;
            let kept = app.call("history.list", &json!({ "component": j["component"], "limit": 10_000 }))?;
            let kept = kept["rows"].as_array().into_iter().flatten().filter(|r| r["job"] == *id).count();
            Draft::new(w, "card.delete_job", json!([j["rev"], kept])).which(&[job_line(&j, w)]).counts("card.also", &[("card.stays_history", &json!(kept))]).done()
        }
        "hours" => {
            let all = app.call("hours.get", &json!({ "component": args["component"] }))?;
            let row = within(all["rows"].as_array().cloned().unwrap_or_default())?;
            let also = gone("hours")?;
            Draft::new(w, "card.delete_hours", json!([row, also]))
                .which(&[format!("{} · {} · {}", s(&all, "name"), s(&row, "on"), w.hours(&row["hours"]))])
                .row("card.count", also["readings"].to_string())
                .done()
        }
        "stay" => {
            let r = within(all(app, "stay.list", &json!({}))?)?;
            let line = [w.vessel(&r["vessel"]).text(), w.t(&format!("stay.{}", s(&r, "kind"))), s(&r, "place"), format!("{} – {}", s(&r, "start_on"), s(&r, "end_on"))];
            Draft::new(w, "card.delete_stay", r.clone()).which(&[line.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ")]).done()
        }
        "comment" => {
            let r = within(all(app, "comments.list", &json!({}))?)?;
            Draft::new(w, "card.delete_comment", r.clone()).which(&[format!("{}: {}", s(&r, "by"), clip(&s(&r, "text"), 300))]).row("col.job", s(&r, "job_name")).done()
        }
        "rank" | "department" => {
            let (key, title) = if what == "rank" { ("ranks", "card.delete_rank") } else { ("depts", "card.delete_dept") };
            let row = within(app.call("state", &json!({}))?[key].as_array().cloned().unwrap_or_default())?;
            Draft::new(w, title, row.clone()).which(&[s(&row, "name")]).done()
        }
        _ => {
            let mut given = ["definition", "part", "completion"].into_iter().filter(|k| !args[*k].is_null());
            let (Some(kind), None) = (given.next(), given.next()) else {
                return Err(tell("Give the one of `definition`, `part` or `completion` the file belongs to"));
            };
            let of = &args[kind];
            let method = match kind {
                "definition" => "def.get",
                "part" => "part.get",
                _ => "completion.get",
            };
            let row = app.call(method, &json!({ "id": of }))?;
            let file = within(row["files_list"].as_array().cloned().unwrap_or_default())?;
            Draft::new(w, "card.delete_file", file.clone()).which(&[s(&file, "name")]).row("col.what", s(&row, "name")).done()
        }
    }
}
