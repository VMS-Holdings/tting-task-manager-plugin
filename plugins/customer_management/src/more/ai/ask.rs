use super::{COMMON, Story, model, says_schema, story};
use crate::cx::{Cx, How};
use crate::more::plain;
use crate::store;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const MOST: usize = 4;
const QUESTION: usize = 500;
const FOUND: usize = 10;
const WORDS: usize = 8;

const TASK: &str = "You answer a salesperson's `question` about one customer, company or deal from its record.
The input is JSON: `question`, `record` with its values, `related` records, and `activities`, the newest first.
Answer in 1 to 4 short sentences, only with what the activities say, and name in `refs` the ids of the activities each sentence comes from. When they do not say it, give no sentence at all: do not guess, and do not say that it is missing.";

/// Endings a Korean word takes in a question.
const ENDINGS: [&str; 14] = ["에서", "으로", "이랑", "까지", "부터", "은", "는", "이", "가", "을", "를", "에", "의", "로"];

/// `ai.ask`.
pub fn ask(app: &App, args: &Value) -> Rpc {
    let question = plain::clip(&s(args, "q"), QUESTION);
    if question.is_empty() {
        return Err(user("error.nothing"));
    }
    let story = story(app, &args["id"], None)?;
    let mut input = story.input();
    input["question"] = json!(question);
    let answer = if story.acts.is_empty() { None } else { model(app, &format!("{TASK}\n{COMMON}"), &input, &says_schema(MOST)) };
    let Some(answer) = answer else {
        return Ok(json!({ "by": "rules", "says": [], "found": found(app, &story, &question)? }));
    };
    let says = story.says(&answer, MOST);
    // It answered, but nothing it said had an activity behind it, or older activities were not shown to it.
    let unsure = says.is_empty() && (story.total > story.acts.len() || answer["says"].as_array().is_some_and(|a| !a.is_empty()));
    let found = if unsure { found(app, &story, &question)? } else { vec![] };
    Ok(json!({ "by": "model", "says": says, "found": found }))
}

/// The activities with the most words of the question.
fn found(app: &App, story: &Story, question: &str) -> Out<Vec<Value>> {
    let c = app.db()?;
    let cx = Cx::new(app, How::Person);
    let mut hits: HashMap<i64, (usize, Value)> = HashMap::new();
    for word in words(question) {
        let list = store::run(&cx, &c, "activities", &json!({ "id": story.id, "types": super::TYPES, "q": word, "limit": 50 }))?;
        for act in list["rows"].as_array().into_iter().flatten() {
            hits.entry(act["id"].as_i64().unwrap_or(0)).or_insert((0, act.clone())).0 += 1;
        }
    }
    let mut all: Vec<(usize, Value)> = hits.into_values().collect();
    all.sort_by_key(|(n, a)| (std::cmp::Reverse(*n), std::cmp::Reverse(a["at"].as_i64())));
    Ok(all.into_iter().take(FOUND).map(|(_, a)| a).collect())
}

/// Chinese and Japanese have no spaces, so each pair of characters counts as a word there.
pub(super) fn words(question: &str) -> Vec<String> {
    let han = |c: char| ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{30a0}'..='\u{30ff}').contains(&c);
    let mut out: Vec<String> = vec![];
    for word in question.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 2) {
        let chars: Vec<char> = word.chars().collect();
        if chars.iter().any(|c| han(*c)) {
            out.extend(chars.windows(2).filter(|w| w.iter().all(|c| han(*c))).map(|w| w.iter().collect()));
            continue;
        }
        let bare = ENDINGS.iter().find_map(|e| word.strip_suffix(e)).filter(|w| w.chars().count() >= 2);
        out.push(bare.unwrap_or(word).to_string());
    }
    out.dedup();
    out.truncate(WORDS);
    out
}
