//! What stood in the way, for the assistant: in English, with what to do about it.
use super::tell;
use crate::app::App;
use crate::rpc::{Fault, Out};
use serde_json::Value;

fn sentence(key: &str) -> Option<&'static str> {
    Some(match key {
        "error.nothing" => "There is nothing to save.",
        "error.storage" => "It could not be saved on this computer. Nothing was changed.",
        "error.failed" => "This is not possible here. Nothing was changed.",
        "error.gone" => "There is nothing with this id. It may have been deleted; read the list again.",
        "error.name" => "A name is missing.",
        "error.too_many_vessels" => "There can be at most 100 vessels.",
        "error.too_many_parts" => "A vessel can have at most 3,000 parts.",
        "error.too_deep" => "Parts can be at most 8 levels deep.",
        "error.inside_itself" => "A part cannot be moved below itself.",
        "error.number" => "A number is not valid.",
        "error.date" => "A day is not valid. Use YYYY-MM-DD.",
        "error.file" => "The file cannot be read.",
        "error.sheet_many" => "At most 200 rows can be added at once.",
        "error.intervals" => "The intervals are not valid. There can be at most 4, each with the fields of its kind.",
        "error.reason" => "A reason is missing.",
        "error.changed" => "Something was saved meanwhile, so nothing was done. Read it again and call it again.",
        "bad.future" => "the day is still to come",
        "bad.before_start" => "the day is before the first due day {on}",
        "bad.need_hours" => "running hours at that time are needed",
        "bad.hours_range" => "running hours on that day must be between {min} and {max}",
        "bad.hours_low" => "running hours on that day must be at least {min}",
        "bad.hours_high" => "running hours on that day can be at most {max}",
        "bad.negative" => "it cannot be below 0",
        "bad.too_big" => "it can be at most {max}",
        "bad.waiting" => "a finished job already waits for approval",
        "bad.already" => "it is already done or decided",
        "bad.moves_full" => "it was moved as often as the settings allow",
        "bad.move_past" => "the new day must be today or later",
        "bad.move_waiting" => "a new date already waits for approval",
        "bad.no_due" => "it has no due day to move",
        "bad.stay_order" => "the last day is before the first",
        "bad.not_latest" => "only the latest record of a job can be taken back",
        "bad.duplicate" => "the same job is in the input twice",
        "bad.job" => "the job is missing",
        _ => return None,
    })
}

/// An error of a method, which is a key of the words on the screen.
pub fn explain(app: &App, e: Fault) -> Fault {
    let key = &e.1;
    if !(key.starts_with("error.") || key.starts_with("bad.")) {
        return e;
    }
    tell(sentence(key).map_or_else(|| app.env().texts.t("en", key, &[]), String::from))
}

/// A method that saved nothing says so in its answer.
pub fn refused(out: Value) -> Out<Value> {
    if !out["gone"].is_null() {
        return Err(crate::rpc::user("error.gone"));
    }
    if !out["conflict"].is_null() {
        return Err(tell(format!("It was changed since `rev`, so nothing was saved. Now: {}. Read it again and call it again.", out["conflict"])));
    }
    let Some(rows) = out["bad"].as_array().filter(|b| !b.is_empty()) else { return Ok(out) };
    let line = |b: &Value| {
        let key = b["error"].as_str().unwrap_or_default();
        let vars = b["vars"].as_object().into_iter().flatten();
        let text = vars.fold(sentence(key).unwrap_or(key).to_string(), |t, (k, v)| t.replace(&format!("{{{k}}}"), v.as_str().unwrap_or(&v.to_string())));
        let row = b["i"].as_i64().map(|i| format!("rows[{i}]"));
        let id = b["id"].as_i64().map(|i| format!("id {i}"));
        let field = b["field"].as_str().filter(|f| !f.is_empty()).map(String::from);
        let at: Vec<String> = [row, id, field].into_iter().flatten().collect();
        if at.is_empty() { text } else { format!("{}: {text}", at.join(", ")) }
    };
    let more = if rows.len() > 20 { format!(" And {} more.", rows.len() - 20) } else { String::new() };
    Err(tell(format!("Nothing was saved. {}.{more}", rows.iter().take(20).map(line).collect::<Vec<_>>().join("; "))))
}
