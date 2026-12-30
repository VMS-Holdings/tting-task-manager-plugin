use super::{COMMON, Story, model, story};
use crate::cx::{self, Cx, How};
use crate::more::when::{self, Base};
use crate::more::{money, plain};
use crate::store;
use chrono::NaiveDate;
use plugin_kit::App;
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

const ABOUT: usize = 500;

const TASK: &str = "You draft a follow-up email that a salesperson will read, correct and send to a customer.
The input is JSON: `to` is who gets it, `from` the sender's name, `about` what the mail is for (when there is one), `record` with its values, `related` records, and `activities`, the newest first.
- `subject`: short and specific, no more than 60 characters.
- `body`: 4 to 10 lines of plain text. Address the person by name, take up what was last talked about, say what `about` asks for, and end with one clear request or next step and the sender's name.
Write only what the activities say. Never add a price, discount, date, deadline or promise that is not there. When a day is still to be set, ask which day suits. Leave no blanks or brackets to fill in: leave out what you do not know, also the names.
Notes are the salesperson's own: do not repeat to the customer what is said there about them, their budget or their boss.
Be polite and businesslike. In Korean use the 하십시오 and 해요 styles a company writes to a customer in, such as 안녕하세요, 보내 드립니다 and 부탁드려요.";

/// `ai.mail`.
pub fn mail(app: &App, args: &Value) -> Rpc {
    let story = story(app, &args["id"], None)?;
    let about = plain::clip(&s(args, "about"), ABOUT);
    let to = to(&story);
    let mut input = story.input();
    for (key, value) in [("to", &to), ("from", &story.me), ("about", &about)] {
        if !value.is_empty() {
            input[key] = json!(value);
        }
    }
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["subject", "body"], "properties": { "subject": { "type": "string" }, "body": { "type": "string" } } });
    let (subject, body) = frame(app, &story, &to);
    let common = COMMON.split_once(" In Korean").map_or(COMMON, |c| c.0);
    let answer = model(app, &format!("{TASK}\n{common} Do not put activity ids into the text."), &input, &schema);
    let Some(answer) = answer else { return Ok(json!({ "by": "rules", "subject": subject, "body": body })) };
    let known = Known::of(&story, &about, &input);
    let said = |key: &str| answer[key].as_str().unwrap_or_default().trim().to_string();
    let draft = known.keep(&said("body"));
    // With much of it gone the rest is no mail any more.
    if draft.chars().count() * 2 < said("body").chars().count() || draft.is_empty() {
        return Ok(json!({ "by": "rules", "subject": subject, "body": body }));
    }
    let line = plain::clip(&said("subject").replace('\n', " "), 200);
    let line = if line.is_empty() || known.invents(&line) { subject } else { line };
    Ok(json!({ "by": "model", "subject": line, "body": draft }))
}

/// The contact itself, or the first one of the deal or the company.
fn to(story: &Story) -> String {
    let own = (story.kind() == "contact").then_some(&story.rec["name"]);
    own.or(story.ties["contact"].get(0).map(|t| &t["name"])).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Only the name and the day of the last contact.
fn frame(app: &App, story: &Story, to: &str) -> (String, String) {
    let cx = Cx::new(app, How::Person);
    let last = story.rec["calc"]["last_contact"].as_i64().map(|ms| store::date_text(&cx, cx::day_of(ms)));
    let start = if to.is_empty() { app.t("mail.start", &[]) } else { app.t("mail.start_name", &[("name", to.into())]) };
    let about = last.map_or_else(|| app.t("mail.first", &[]), |day| app.t("mail.last", &[("day", day)]));
    let lines = [start, about, app.t("mail.end", &[]), story.me.clone()];
    (app.t("mail.subject", &[]), lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n\n"))
}

/// The amounts and days somebody did say.
struct Known<'a> {
    text: String,
    amounts: Vec<i64>,
    days: HashSet<NaiveDate>,
    story: &'a Story,
}

impl<'a> Known<'a> {
    fn of(story: &'a Story, about: &str, input: &Value) -> Self {
        let base = Base::at(story.now, &story.lang);
        let mut days: HashSet<NaiveDate> = when::days(about, base).into_iter().flatten().collect();
        days.insert(base.now.date());
        for a in &story.acts {
            days.extend(story.days(a));
        }
        days.extend(story.rec["v"]["close"].as_str().and_then(cx::day));
        let amounts = story.rec["v"]["amount"].as_i64().into_iter().collect();
        Known { text: format!("{about}\n{}", texts(input)), amounts, days, story }
    }

    fn invents(&self, text: &str) -> bool {
        money::unknown(text, &self.text, &self.amounts, &self.story.currency) || self.story.strange_day(text, &self.days)
    }

    /// Without the sentences that name an amount or a day nobody said.
    fn keep(&self, body: &str) -> String {
        let line = |line: &str| {
            let kept: String = sentences(line).into_iter().filter(|s| !self.invents(s)).collect();
            (!kept.trim().is_empty() || line.trim().is_empty()).then(|| kept.trim_end().to_string())
        };
        body.lines().filter_map(line).collect::<Vec<_>>().join("\n").trim().to_string()
    }
}

fn texts(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(texts).collect::<Vec<_>>().join("\n"),
        Value::Object(o) => o.values().map(texts).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// A sentence ends at a sign with a space after it, or at one that needs none.
pub fn sentences(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(last) = out.last_mut() {
            last.push(c);
        }
        if "。！？".contains(c) || (".!?".contains(c) && chars.peek() == Some(&' ')) {
            out.push(String::new());
        }
    }
    out
}
