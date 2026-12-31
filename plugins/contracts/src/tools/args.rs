//! The arguments of the tools: what each one is, and whether a call fits.
use super::{MOST, SETTLED, tell};
use crate::rpc::Out;
use crate::{alerts, dates};
use serde_json::{Value, json};

pub fn object(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

/// One argument means the same in every tool.
pub fn argument(name: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let date = |about: &str| json!({ "type": "string", "format": "date", "description": about });
    let count = |least: i64, most: i64, about: &str| json!({ "type": "integer", "minimum": least, "maximum": most, "description": about });
    let from = |least: i64, about: &str| json!({ "type": "integer", "minimum": least, "description": about });
    let id = |about: &str| from(1, about);
    let on = |about: &str| json!({ "type": "boolean", "description": about });
    let of = |values: &[&str], about: &str| json!({ "type": "string", "enum": values, "description": about });
    let ids = |about: &str| json!({ "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 1, "maxItems": MOST, "description": about });
    let texts = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MOST, "description": about });
    match name {
        "q" => text("Words to look for. In texts, two letters or more."),
        "state" => of(&["ok", "wait"], "ok: registered (when left out). wait: still to be checked."),
        "status" => json!({ "type": "array", "items": { "type": "string", "enum": ["on", "ahead", "past", "ended"] }, "description": "on: running. ahead: not started. past: the end has gone by. ended: settled as ended." }),
        "folder_id" => id("Of a folder, from contracts_folders. Folders inside it count too."),
        "folder_ids" => ids("Of folders, from contracts_folders."),
        "type_id" => id("Of a type, from contracts_types."),
        "type_ids" => ids("Of types, from contracts_types."),
        "party" => text("Part of the counterparty's name."),
        "date_key" => text("The date that `from` and `to` are about: ends when left out, or signed, starts, notice, change_by, or an added date field."),
        "from" => date("First day, YYYY-MM-DD."),
        "to" => date("Last day, YYYY-MM-DD."),
        "amount_min" | "amount_max" => text("Decimal text, included."),
        "empty_key" => text("Only contracts with no value in this field."),
        "sort" => text("Field key, or name, folder, type, no, created, status."),
        "down" => on("The largest or latest first."),
        "page" => from(1, "From 1."),
        "offset" => from(0, "Where to go on: `next_offset` of the answer before."),
        "keys" => texts("Field keys, from contracts_fields."),
        "key" => text("Field key: ends, notice, signed, starts, change_by, or f and a number for added fields. For a rule also `due`: the day for notice, or the end when there is none."),
        "contract_id" => id("Of a contract."),
        "contract_ids" => ids("Of contracts."),
        "file_id" => id("Of a file, from contracts_read."),
        "file_ids" => ids("Of files, from contracts_read."),
        "import_id" => id("From contracts_imports."),
        "import_file_id" => id("Of one file of the import. All that failed when left out."),
        "job_id" => id("From the answer that started the work."),
        "chat_id" => id("Of a talk, from contracts_chats."),
        "chat_kind" => of(&["ask", "draft"], "ask when left out."),
        "id" => id("Of the thing this tool is about. For an issue to add: of the review."),
        "ids" => ids("Of what is to be deleted."),
        "name" => text("Its name."),
        "title" => text("Its title."),
        "label" => text("Such as an annex."),
        "text" => text("Plain text, one paragraph on each line. At most 12,000 characters for a contract."),
        "register" => on("True only when the user said to register it without checking."),
        "fields" => {
            let one = json!({ "key": text("party, signed, starts, ends, amount, auto, notice, change_by, or an added one such as f3."),
                "value": text("Dates as YYYY-MM-DD, amounts as decimal text, yes and no as 1 and 0, a choice by its exact words. Empty clears it."),
                "currency": text("For an amount, ISO code."), "n": from(0, "For notice instead of a value: how long before the end."), "unit": of(&["m", "d"], "Of `n`: months or days.") });
            json!({ "type": "array", "items": object(one, &["key"]), "maxItems": MOST, "description": "Only what the user said or the contract says." })
        }
        "kind" => of(&["text", "number", "date", "choice", "check"], "What the field holds."),
        "filled_by" => of(&["ai", "me"], "Who fills it. me when left out."),
        "about" => text("What it means or what to do, up to 1,000 characters."),
        "options" => texts("The choices of a choice field."),
        "choices" => json!({ "type": "array", "items": object(json!({ "old": text("As it is now. Left out for a new one."), "name": text("As it should be.") }), &["name"]), "description": "All choices the field should have." }),
        "sort_by" => of(&["folder", "type"], "What to choose."),
        "currency" => text("ISO code."),
        "country" => text("Two letters."),
        "alert_kind" => of(&["before", "regular", "event"], "What sort of alert."),
        "date" => date("Of the event, YYYY-MM-DD."),
        "points" => {
            let point = json!({ "n": count(0, alerts::REACH, "Days."), "side": of(&["before", "on", "after"], "Of the date."), "time": text("HH:MM, 09:00 when left out.") });
            json!({ "type": "array", "minItems": 1, "maxItems": 5, "items": object(point, &["n", "side"]), "description": "When to tell, in days from the date." })
        }
        "every" => of(&["week", "month"], "How often."),
        "day" => count(0, 31, "Of the week, 0 for Sunday to 6, or of the month, 1 to 31."),
        "time" => text("HH:MM."),
        "within" => count(1, 180, "1 to 180 days."),
        "tell_none" => on("Also when no contract is near. True when left out."),
        "on" => on("Whether it is on."),
        "rule_kind" => of(&["renew", "do"], "renew: to renew or end. do: something else has to be done."),
        "days" => count(0, alerts::REACH, "Days from the date. 30 when left out."),
        "side" => of(&["before", "on", "after"], "Of the date."),
        "done" => on("What was settled instead of what waits."),
        "items" => {
            let one = json!({ "id": id("From contracts_renewals, not of the contract."), "way": of(&["renew", "end", "other"], "What was decided."),
                "new_end": date("For renew: YYYY-MM-DD, later than the end now. One more term when left out."), "title": text("Of the record. Written for you when left out."), "body": text("Of the record.") });
            json!({ "type": "array", "minItems": 1, "maxItems": SETTLED, "items": object(one, &["id", "way"]), "description": "What was decided about each." })
        }
        "draft_id" => id("Of a draft."),
        "parties" => {
            let one = json!({ "key": text("a, b, …"), "name": text("Its name."), "role": text("What it is in the contract.") });
            json!({ "type": "array", "minItems": 2, "maxItems": 6, "items": object(one, &["key", "name"]), "description": "All parties." })
        }
        "step" => of(&["mode", "side", "topics", "notes"], "The question."),
        "value" => json!({ "description": "Text, or a list of keys for topics.", "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }] }),
        "issue_id" => id("Of an issue, from contracts_reviews."),
        "risk" => of(&["high", "mid", "low", "ask"], "How bad it is for the user's side. ask: they have to look into it."),
        "problem" => text("Why it matters, in the user's language."),
        "old" => text("Words of the contract."),
        "new" => text("Wording in the language of the contract."),
        "block" => from(0, "Number of a block, from the `text` of contracts_reviews."),
        "choice" => of(&["mine", "theirs", "fresh"], "The wording there was, the other side's, or the new suggestion."),
        "reason" | "comment" => text("Up to 1,000 characters."),
        "who" => of(&["us", "them"], "Whose document it is."),
        "memo" => text("A note about the version."),
        "version" | "other_version" => from(1, "Number of a version."),
        "status_to" => of(&["open", "sent", "done", "stop"], "sent: waiting for the other side. stop: given up."),
        "form" => text("Of a form, from the `forms` of contracts_drafts."),
        "answers" => json!({ "type": "object", "additionalProperties": {}, "description": "By the keys of the questions. Dates as YYYY-MM-DD, money as decimal text, several choices as a list, items as a list of name, n and price." }),
        "format" => of(&["docx", "txt"], "Word when left out."),
        _ => json!({}),
    }
}

fn wrong(at: &str, what: &str) -> Out<()> {
    Err(tell(format!("{at} must be {what}. Nothing was done.")))
}

/// Holds the arguments of a call against what the tool says it takes. `at` names the place in them.
pub fn fits(schema: &Value, v: &Value, at: &str) -> Out<()> {
    match schema["type"].as_str().unwrap_or_default() {
        "object" => {
            let Some(given) = v.as_object() else { return wrong(at, "an object") };
            let props = schema["properties"].as_object();
            for (k, x) in given.iter().filter(|(_, x)| !x.is_null()) {
                let Some(own) = props.and_then(|p| p.get(k)).or(Some(&schema["additionalProperties"]).filter(|a| a.is_object())) else {
                    let takes: Vec<&str> = props.into_iter().flatten().map(|(k, _)| k.as_str()).collect();
                    return Err(tell(format!("{at} does not take `{k}`. It takes: {}. Nothing was done.", if takes.is_empty() { "nothing".into() } else { takes.join(", ") })));
                };
                fits(own, x, &format!("`{k}`"))?;
            }
            match schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v[*k].is_null()) {
                Some(k) => Err(tell(format!("{at} needs `{k}`. Nothing was done."))),
                None => Ok(()),
            }
        }
        "array" => {
            let Some(list) = v.as_array() else { return wrong(at, "a list") };
            let (least, most) = (schema["minItems"].as_u64().unwrap_or(0) as usize, schema["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
            if list.len() < least || list.len() > most {
                return wrong(at, &if most == usize::MAX { format!("a list of {least} or more") } else { format!("a list of {least} to {most}") });
            }
            list.iter().try_for_each(|x| fits(&schema["items"], x, at))
        }
        "string" => match (v.as_str(), schema["enum"].as_array()) {
            (None, _) => wrong(at, "a text"),
            (_, Some(of)) if !of.contains(v) => wrong(at, &format!("one of: {}", of.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))),
            (Some(s), _) if schema["format"] == "date" && dates::parse(s).is_none() => wrong(at, "a real day as YYYY-MM-DD"),
            _ => Ok(()),
        },
        "integer" => match (v.as_i64(), schema["minimum"].as_i64(), schema["maximum"].as_i64()) {
            (Some(n), least, most) if least.is_none_or(|l| n >= l) && most.is_none_or(|m| n <= m) => Ok(()),
            (_, Some(least), Some(most)) => wrong(at, &format!("a whole number from {least} to {most}")),
            (_, Some(least), None) => wrong(at, &format!("a whole number from {least}")),
            _ => wrong(at, "a whole number"),
        },
        "boolean" if !v.is_boolean() => wrong(at, "true or false"),
        _ => match schema["anyOf"].as_array() {
            Some(ways) if !ways.iter().any(|w| fits(w, v, at).is_ok()) => wrong(at, "a text or a list of texts"),
            _ => Ok(()),
        },
    }
}

/// The answers to the questions of a form: each to a question there is, in the shape it asks for.
pub fn answered(questions: &[&Value], answers: &Value) -> Out<()> {
    let known: Vec<&str> = questions.iter().filter_map(|q| q["key"].as_str()).collect();
    for (key, v) in answers.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        let at = format!("`{key}`");
        let Some(q) = questions.iter().find(|q| q["key"] == **key) else {
            return Err(tell(format!("{at} is no question of this form. Its questions: {}. Nothing was done.", known.join(", "))));
        };
        let options: Vec<&str> = q["options"].as_array().into_iter().flatten().filter_map(|o| o["value"].as_str().or(o.as_str())).collect();
        let text = json!({ "type": "string" });
        match q["kind"].as_str().unwrap_or_default() {
            "items" => fits(&json!({ "type": "array", "maxItems": 200, "items": object(json!({ "name": text, "n": text, "price": text }), &["name"]) }), v, &at)?,
            "checks" => fits(&json!({ "type": "array", "items": { "type": "string", "enum": options } }), v, &at)?,
            "radio" if v != "" => fits(&json!({ "type": "string", "enum": options }), v, &at)?,
            "date" if v != "" => fits(&json!({ "type": "string", "format": "date" }), v, &at)?,
            kind => {
                fits(&text, v, &at)?;
                let most = if kind == "long" { 4000 } else { 300 };
                if v.as_str().is_some_and(|s| s.chars().count() > most) {
                    return wrong(&at, &format!("at most {most} characters"));
                }
            }
        }
    }
    Ok(())
}
