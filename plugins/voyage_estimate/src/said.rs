//! How things are told to the assistant: errors in English, times as the port reads them, numbers without a tail.
use crate::clock;
use crate::val::{rows, text};
use plugin_kit::rpc::{Fault, Rpc};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{done, tell};

const ERRORS: &[(&str, &str)] = &[
    ("error.gone", "There is nothing with that id, or it was deleted. voyage_estimate_trash lists what can be restored."),
    ("error.done_voyage", "This voyage is finished. Call `reopen` of voyage_estimate_edit_voyage first, when the user wants to change it."),
    ("error.has_left", "Items are left to enter. voyage_estimate_voyages lists them under `left`."),
    ("error.too_many", "That is more than fits here."),
    ("error.last_option", "An estimate keeps at least one option."),
    ("error.ai", "The model did not answer. Enter the values with the edit tools."),
    ("error.too_long", "The text is longer than 40,000 characters."),
    ("error.too_big", "The file is larger than 10 MB."),
    ("error.file_kind", "Only PDF, PNG, JPEG and text files can be read."),
    ("error.nothing", "Give `text` or `file`."),
    ("error.nothing_found", "Nothing to take was found in it."),
    ("error.no_link", "The laytime result is not there. Read voyage_estimate_voyages with `laytime` first."),
    ("error.taken", "It is in the voyage already."),
    ("error.storage", "The storage of this computer failed."),
    ("error.failed", "It failed. Try again."),
    ("bad.number", "A value must be a number, or a time as 2027-01-07T08:00."),
    ("bad.range", "A value is outside what the cell takes."),
    ("bad.speed", "A speed must be above 0 and at most 40 knots."),
    ("bad.speed_between", "The speed must lie between the slowest and the fastest set of the ship."),
    ("bad.zone_miles", "`zone_miles` cannot be more than `miles`."),
    ("bad.percent", "Commissions and tax together must stay under 100%."),
    ("bad.rate", "A currency rate must be above 0."),
    ("bad.no_currency", "Set the rate of that currency first, at `rates/<currency>/rate`. A currency has three letters."),
    ("bad.name", "Give a name."),
    ("bad.order", "An arrival must be after the sailing before it, and a sailing after its arrival."),
    ("bad.rob", "More is left on sailing than was there on arrival and taken."),
    ("bad.rob_sea", "More is left on arrival than on the sailing before it."),
    ("bad.period", "The end must be later than the start, and an off-hire must have ended before the voyage is finished."),
    ("bad.overlap", "Off-hires at the same time add up to more than 100%."),
    ("bad.steps", "The earlier hire periods are longer than the whole."),
    ("bad.start_first", "Set `start` first."),
    ("bad.all_fixed", "Every cargo is fixed. Leave one free."),
    ("bad.negative", "The answer is below 0, so it cannot be applied."),
    ("bad.no_share_miles", "A cargo has no distance, so the sum cannot be shared by miles."),
    ("bad.no_answer", "There is no answer under these conditions."),
    ("bad.lock", "Without revenue nothing can be locked."),
    ("bad.locked", "The profit is locked. Set `lock` to null before changing a rate."),
    ("bad.neighbours", "Only neighbouring rows of the same type can be linked."),
    ("bad.first_leg", "The first row must stay the start."),
    ("bad.path", "There is no such cell, or a value it does not take."),
];

pub fn english(e: Fault) -> Fault {
    ERRORS.iter().find(|(key, _)| *key == e.1).map_or(e, |(_, said)| tell(format!("{said} Nothing was changed.")))
}

pub fn why(key: &Value) -> Value {
    ERRORS.iter().find(|(k, _)| key == k).map_or(key.clone(), |(_, said)| json!(said))
}

/// Numbers to four decimals.
pub fn short(v: &mut Value) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(short),
        Value::Object(o) => o.values_mut().for_each(short),
        Value::Number(x) if x.is_f64() => *v = json!((x.as_f64().unwrap_or(0.0) * 1e4).round() / 1e4),
        _ => {}
    }
}

fn local(v: &mut Value, tz: &str) {
    if let Some(ms) = v.as_i64() {
        *v = json!(clock::shown(ms, tz).replace(' ', "T"));
    }
}

/// Every time under one of these names, in the time of one port.
pub fn times(v: &mut Value, names: &[&str], tz: &str) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(|v| times(v, names, tz)),
        Value::Object(o) => o.iter_mut().for_each(|(k, v)| if names.contains(&k.as_str()) { local(v, tz) } else { times(v, names, tz) }),
        _ => {}
    }
}

/// A sheet as the assistant reads it. Times have the form the edit tools take.
pub fn sheet(mut v: Value) -> Value {
    let zones: Vec<(String, String)> = rows(&v["body"]["legs"]).iter().map(|l| (text(&l["id"]).to_string(), text(&l["tz"]).to_string())).collect();
    let home = zones.first().map(|z| z.1.clone()).unwrap_or_default();
    for (i, (id, tz)) in zones.iter().enumerate() {
        times(&mut v["body"]["legs"][i]["record"], &["arrived", "sailed"], tz);
        if v["calc"]["legs"][id].is_object() {
            times(&mut v["calc"]["legs"][id], &["arrive", "sail"], tz);
        }
    }
    local(&mut v["body"]["start"], &home);
    times(&mut v["body"]["tc"], &["until"], &home);
    times(&mut v["calc"]["tc"], &["start", "end"], &home);
    if v["voyage"].is_object() {
        let head = &mut v["voyage"];
        for k in ["first", "before", "alert"] {
            head.as_object_mut().map(|o| o.remove(k));
        }
        offhires(&mut head["offhires"], &zones);
        times(&mut head["milestones"], &["taken_at"], "UTC");
    }
    for k in ["undo", "redo", "seq"] {
        v.as_object_mut().map(|o| o.remove(k));
    }
    short(&mut v);
    v
}

pub fn offhires(v: &mut Value, zones: &[(String, String)]) {
    for o in v.as_array_mut().into_iter().flatten() {
        let tz = zones.iter().find(|(id, _)| o["leg"] == id.as_str()).or(zones.first()).map(|z| z.1.clone()).unwrap_or_default();
        times(o, &["from", "to"], &tz);
    }
}

/// The answer to a change of a sheet: where it stands now, and how to take the change back.
pub fn changed(v: &Value, undo: &str) -> Rpc {
    if let Some(clash) = v["conflicts"].as_array() {
        let now: Vec<String> = clash.iter().map(|c| format!("{} is now {}", text(&c["path"]), c["now"])).collect();
        return Err(tell(format!("Somebody changed it meanwhile, so nothing was saved: {}.", now.join("; "))));
    }
    let k = &v["calc"];
    let mut out = json!({ "doc": v["doc"], "name": v["name"], "kind": v["kind"], "currency": v["body"]["currency"], "profit": k["profit"], "daily": k["daily"], "days": k["days"], "checks": v["checks"], "notes": v["notes"], "undo": undo });
    for key in ["added", "filled", "skipped", "deleted", "same"].into_iter().filter(|key| !v[*key].is_null()) {
        out[key] = v[key].clone();
    }
    if v["estimate"].is_object() {
        out["estimate_id"] = v["estimate"]["id"].clone();
    }
    if v["voyage"].is_object() {
        out["voyage_id"] = v["voyage"]["id"].clone();
        out["left"] = v["voyage"]["left"].clone();
    }
    if v["body"]["lock"].is_object() {
        out["rates"] = rows(&v["body"]["cargo"]).iter().map(|c| json!({ "cargo": c["id"], "rate": c["rate"] })).collect();
    }
    short(&mut out);
    let skipped = if v["skipped"].as_i64().unwrap_or(0) > 0 { " Cells that others changed since were left alone." } else { "" };
    done(format!("Done. Profit of {} is now {} {}.{skipped} {undo}", text(&v["name"]), out["profit"], text(&out["currency"])), out)
}
