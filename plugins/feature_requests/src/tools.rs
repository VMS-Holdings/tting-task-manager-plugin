//! What an AI can do here: the same data and actions as the screens, through the same functions. What cannot be taken back comes
//! with a card for the person. The card and the work are one plan, made again when it runs: when the words are no longer the same,
//! nothing runs.
use crate::app::App;
use crate::calc::{clip, money_text, squeeze};
use crate::db::{count, one};
use crate::read::PASTE;
use crate::requests::{KINDS, PRIORITIES, SORTS, STATUSES};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, given, id, s, user, yes};
use crate::{companies, inbox, requests, samples};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// One action of a tool that changes something.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// Needs the app's model or the reading that goes on in the app, so not for assistants outside it.
    inside: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// Methods that only say beforehand what it would do, as its card does.
    foretells: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, inside: false, covers: &[], foretells: &[] };

/// A tool that changes one kind of thing, one of `acts` at a time.
struct Edit {
    name: &'static str,
    about: &'static str,
    acts: &'static [Act],
}

const LIST: &str = "feature_requests_list";
const GET: &str = "feature_requests_get";
const INBOX: &str = "feature_requests_inbox";
const TEXTS: &str = "feature_requests_texts";
const COMPANIES: &str = "feature_requests_companies";
const EDIT_REQUEST: &str = "edit_feature_request";
const EDIT_EVIDENCE: &str = "edit_feature_request_evidence";
const EDIT_INBOX: &str = "edit_feature_request_inbox";
const EDIT_TEXT: &str = "edit_feature_request_text";
const EDIT_COMPANY: &str = "edit_feature_request_company";
const SAMPLES: &str = "feature_requests_samples";

const EDITS: [Edit; 6] = [
    Edit {
        name: EDIT_REQUEST,
        about: "Adds and changes feature requests. What customers said about them is changed with `edit_feature_request_evidence`.",
        acts: &[
            Act { name: "create", does: "Adds a request. Look for a similar one first with `feature_requests_list` and `similar_to`.", needs: &["title"], may: &["description", "area", "evidence"], covers: &["requests.add"], ..ACT },
            Act { name: "update", does: "Changes what is given and keeps the rest.", needs: &["id"], may: &["title", "description", "status", "area"], covers: &["requests.update"], ..ACT },
            Act { name: "summarize", does: "Sums up all evidence of a request: the shared problem, where customers differ, what to ask them. With `save` it goes to the end of the description.", needs: &["id"], may: &["save"], inside: true, covers: &["requests.summarize"], ..ACT },
            Act { name: "save_summary", does: "Puts the summary a request has already at the end of its description, as it is.", needs: &["id"], covers: &["requests.keep_summary"], ..ACT },
            Act { name: "merge", does: "Moves all evidence of `from` into `id` and removes `from`. Cannot be undone.", needs: &["id", "from"], asks: true, covers: &["requests.merge"], foretells: &["requests.merge_look"], ..ACT },
            Act { name: "delete", does: "Deletes a request with its evidence. Cannot be undone.", needs: &["id"], asks: true, covers: &["requests.remove"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_EVIDENCE,
        about: "Adds and changes the evidence of feature requests: what one customer said, in their own words.",
        acts: &[
            Act { name: "add", does: "Adds what one customer said to a request.", needs: &["request_id", "quote"], may: &["person", "company", "priority"], covers: &["requests.add_evidence"], ..ACT },
            Act { name: "update", does: "Corrects one piece of evidence.", needs: &["evidence_id"], may: &["quote", "person", "company", "priority"], covers: &["requests.update_evidence"], ..ACT },
            Act { name: "move", does: "Moves evidence to the request `to`, or into a new request when `to` is left out.", needs: &["evidence_id"], may: &["to", "title"], covers: &["requests.move_evidence"], ..ACT },
            Act { name: "delete", does: "Deletes one piece of evidence. Cannot be undone.", needs: &["evidence_id"], asks: true, covers: &["requests.remove_evidence"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_INBOX,
        about: "Handles the proposals the AI made from customer texts. Approve only what the user told you to approve: show the proposals first and ask.",
        acts: &[
            Act { name: "approve", does: "Puts the evidence into its request, or makes the new request. Returns votes and rank before and after. Can be undone.", needs: &["ids"], covers: &["inbox.approve"], ..ACT },
            Act { name: "attach", does: "Points waiting proposals at the request `to` instead. They still wait for approval.", needs: &["ids", "to"], covers: &["inbox.attach"], ..ACT },
            Act { name: "as_new", does: "Turns waiting proposals into new requests, or changes title, description and area of ones that are. They still wait for approval.", needs: &["ids"], may: &["title", "description", "area"], covers: &["inbox.as_new", "inbox.edit"], ..ACT },
            Act { name: "discard", does: "Discards waiting proposals.", needs: &["ids"], covers: &["inbox.discard"], ..ACT },
            Act { name: "remove_evidence", does: "Takes one piece of evidence off a waiting proposal. Taking the last one discards the proposal.", needs: &["quote_id"], covers: &["inbox.remove_evidence"], ..ACT },
            Act { name: "restore", does: "Brings discarded proposals back.", needs: &["ids"], covers: &["inbox.restore"], ..ACT },
            Act { name: "undo", does: "Takes back approvals: removes the evidence they added and the requests they made, and the proposals wait again.", needs: &["ids"], covers: &["inbox.undo"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_TEXT,
        about: "Puts in what customers wrote (chats, mails, reviews, meeting notes) and lets the AI find the feature requests in it. Reading goes on in the background, one text at a time: look at `feature_requests_inbox` for the proposals.",
        acts: &[
            Act { name: "add", does: "Keeps a text and starts reading it. Give either `text` or `csv`, the original and not a summary.", may: &["text", "company", "person", "csv", "columns", "kind", "again"], inside: true, covers: &["inbox.read"], foretells: &["inbox.csv"], ..ACT },
            Act { name: "resume", does: "Goes on with a stopped or failed text.", needs: &["text_id"], inside: true, covers: &["inbox.resume"], ..ACT },
            Act { name: "stop", does: "Stops the reading that goes on. What was found stays.", inside: true, covers: &["inbox.stop"], ..ACT },
            Act { name: "delete", does: "Deletes the original of a text. Evidence and proposals from it stay. Cannot be undone.", needs: &["text_id"], asks: true, covers: &["inbox.remove_text"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_COMPANY,
        about: "Keeps the companies and what each pays per month. The revenue order of requests uses these amounts.",
        acts: &[
            Act { name: "save", does: "Adds companies or changes their name and monthly revenue. A name that is known already changes that company.", needs: &["companies"], covers: &["companies.save", "companies.paste"], ..ACT },
            Act { name: "delete", does: "Deletes a company that no evidence names. Cannot be undone.", needs: &["company_id"], asks: true, covers: &["companies.remove"], ..ACT },
        ],
    },
    Edit {
        name: SAMPLES,
        about: "Made-up example data for trying this out.",
        acts: &[
            Act { name: "add", does: "Fills in 6 requests, 6 companies and their evidence. Returns an example customer text for `add` of `edit_feature_request_text`.", covers: &["samples.add"], ..ACT },
            Act { name: "remove", does: "Removes the example data. What the user added stays.", asks: true, covers: &["samples.remove"], ..ACT },
        ],
    },
];

/// Methods no tool does the work of.
const LEFT_OUT: [(&str, &str); 2] = [
    ("base.rev", "The widget on the desktop asks it every few seconds whether what it shows has changed."),
    ("companies.look", "Counts, while a person is still typing into the paste window, how many lines are new, changed or unreadable. The assistant reads the lines itself, compares them with `feature_requests_companies` and gives them to `save`, which refuses an amount it cannot read."),
];

/// One table of the storage. `why` says why no tool reads it, or none changes it.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: [Table; 8] = [
    Table { name: "requests", reads: &[LIST, GET], changes: &[EDIT_REQUEST, EDIT_EVIDENCE, EDIT_INBOX, SAMPLES], why: "" },
    Table { name: "companies", reads: &[COMPANIES], changes: &[EDIT_COMPANY, EDIT_REQUEST, EDIT_EVIDENCE, EDIT_INBOX, EDIT_TEXT, SAMPLES], why: "" },
    Table { name: "texts", reads: &[TEXTS], changes: &[EDIT_TEXT, SAMPLES], why: "" },
    Table { name: "proposals", reads: &[INBOX], changes: &[EDIT_INBOX, EDIT_TEXT, SAMPLES], why: "" },
    Table { name: "quotes", reads: &[INBOX], changes: &[EDIT_INBOX, EDIT_TEXT, SAMPLES], why: "" },
    Table { name: "evidence", reads: &[GET], changes: &[EDIT_EVIDENCE, EDIT_REQUEST, EDIT_INBOX, SAMPLES], why: "" },
    Table { name: "history", reads: &[GET], changes: &[EDIT_REQUEST, EDIT_EVIDENCE, EDIT_INBOX, SAMPLES], why: "" },
    Table { name: "settings", reads: &[], changes: &[], why: "A copy of the app's language and of this plugin's settings, for the MCP server that runs without the app. The person changes them in the settings of the app, and each start writes the copy again." },
];

fn props() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let number = |about: &str| json!({ "type": "integer", "description": about });
    let of = |words: &[&str], about: &str| json!({ "type": "string", "enum": words, "description": about });
    let priority = || of(&PRIORITIES, "must: would leave or cannot work without it. high: costs effort each time. nice: good to have. Empty: unknown.");
    let said = json!({ "quote": text("The customer's own words."), "person": text("Who said it."), "company": text("Their company. A new name adds the company."), "priority": priority() });
    json!({
        "id": number("Id of a request, from `feature_requests_list`."),
        "request_id": number("Id of a request, from `feature_requests_list`."),
        "from": number("Id of the request that goes away."),
        "to": number("Id of the request it goes to."),
        "evidence_id": number("Id of a piece of evidence, from `feature_requests_get`."),
        "quote_id": number("Id of a piece of evidence of a waiting proposal, from `feature_requests_inbox`."),
        "text_id": number("Id of a text, from `feature_requests_texts`."),
        "company_id": number("Id of a company, from `feature_requests_companies`."),
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 100, "description": "Ids of proposals, from `feature_requests_inbox`." },
        "title": text("What it should be possible to do, up to 120 letters."),
        "description": text("Up to 5,000 letters."),
        "area": text("Part of the product. Use an existing area when one fits."),
        "status": of(&STATUSES, "open, review (being looked at), planned, doing (in progress), done, closed (will not be built)."),
        "quote": said["quote"], "person": said["person"], "company": said["company"], "priority": said["priority"],
        "evidence": { "type": "array", "maxItems": 50, "description": "What customers said.", "items": { "type": "object", "properties": said, "required": ["quote"], "additionalProperties": false } },
        "save": { "type": "boolean", "description": "Also add the summary to the end of the description." },
        "text": text("What customers wrote, up to 20,000 letters."),
        "csv": text("A file with one customer message per line, as CSV with a first line of column names. Up to 300 lines are read."),
        "columns": { "type": "object", "additionalProperties": false, "description": "Which column of `csv` holds what, by its name in the first line. Guessed when left out. `body` is the message.",
            "properties": { "body": { "type": "string" }, "person": { "type": "string" }, "company": { "type": "string" }, "revenue": { "type": "string" }, "kind": { "type": "string" } }, "required": ["body"] },
        "kind": of(&KINDS, "chat when left out."),
        "again": { "type": "boolean", "description": "Read once more what was read before. Ask the user first." },
        "companies": { "type": "array", "minItems": 1, "maxItems": 200, "items": { "type": "object", "additionalProperties": false, "properties": {
            "id": number("Id of a company, to rename it."), "name": text("Company name."),
            "revenue": { "type": ["number", "null"], "minimum": 0, "description": "Monthly revenue in the currency shown. null: unknown." } } } },
    })
}

/// What `person` and `company` mean when they stand beside a whole text and not beside a quote.
fn of_the_text(k: &str) -> Option<Value> {
    ["person", "company"].contains(&k).then(|| json!({ "type": "string", "description": format!("Only with `text`, and only when all of it is from one {k}.") }))
}

fn reads() -> Vec<Value> {
    let tool = |name: &str, about: &str, props: Value, need: &[&str], covers: &[&str]| {
        json!({ "name": name, "description": about, "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false }, "annotations": { "readOnlyHint": true, "destructiveHint": false }, "covers": covers })
    };
    let mut status = vec!["active", "all"];
    status.extend(STATUSES);
    vec![
        tool(LIST, "Feature requests in order, with votes (people who asked), monthly revenue of the companies that asked, how many call it a must, and their rank. For what to build next, call it with both `votes` and `revenue`.",
            json!({ "sort": { "type": "string", "enum": SORTS, "description": "votes (default), revenue, or recent." }, "status": { "type": "string", "enum": status, "description": "active (default) leaves out done and closed." },
                "area": { "type": "string" }, "query": { "type": "string", "description": "Letters in the title or description." }, "similar_to": { "type": "string", "description": "Gives up to 5 requests whose title is like this one instead of the ordered list." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "20 when left out." } }), &[], &["requests.list", "requests.similar", "base.meta"]),
        tool(GET, "One feature request: numbers, description, the AI's summary, all evidence with ids, and history.", json!({ "id": { "type": "integer" } }), &["id"], &["requests.get"]),
        tool(INBOX, "Proposals the AI made from customer texts, and how far reading has come. `attach` proposals add evidence to an existing request, `new` ones become a request. Nothing counts until it is approved.",
            json!({ "show": { "type": "string", "enum": ["waiting", "handled"], "description": "waiting (default): proposals to decide on. handled: approved and discarded ones." } }), &[], &["inbox.list", "base.meta"]),
        tool(TEXTS, "The customer texts that were put in: when, how far each was read and what was found in it. With `id` the original of one text.",
            json!({ "id": { "type": "integer", "description": "Id of a text, for its original." }, "from_row": { "type": "integer", "minimum": 1, "description": "With `id`, for the lines of a file: the row to begin at. A long file comes in parts, and `next_row` says where the next one begins." } }), &[], &["inbox.texts", "inbox.text"]),
        tool(COMPANIES, "Companies by monthly revenue, with how many requests each asked for and the one it asked for most. With `id` one company and every request it asked for.",
            json!({ "id": { "type": "integer", "description": "Id of a company, for the requests it asked for." } }), &[], &["companies.list", "companies.get"]),
    ]
}

/// Refuses an argument the tool does not know, so that nothing asked for is left out in silence.
fn only(name: &str, args: &Value, takes: &[&str]) -> Out<()> {
    match args.as_object().into_iter().flatten().map(|x| x.0.as_str()).find(|k| !takes.contains(k)) {
        Some(k) => Err(tell(format!("`{name}` does not take `{k}`. It takes: {}", takes.iter().filter(|k| **k != "action").copied().collect::<Vec<_>>().join(", ")))),
        None => Ok(()),
    }
}

impl Edit {
    /// `None` when nothing of it works outside the app.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !(a.asks || a.inside)).collect();
        let all = props();
        let mut takes = Map::new();
        takes.insert("action".into(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }));
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            takes.insert(k.to_string(), of_the_text(k).filter(|_| self.name == EDIT_TEXT).unwrap_or_else(|| all[*k].clone()));
        }
        let names = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let lines: Vec<String> = acts
            .iter()
            .map(|a| {
                let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", names(a.needs)) };
                let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", names(a.may)) };
                format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
            })
            .collect();
        let asks: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let covers: Vec<&str> = acts.iter().flat_map(|a| a.covers.iter().chain(a.foretells)).copied().collect();
        let mut v = json!({ "name": self.name, "description": format!("{}\n{}", self.about, lines.join("\n")),
            "inputSchema": { "type": "object", "properties": takes, "required": ["action"], "additionalProperties": false }, "annotations": { "readOnlyHint": false, "destructiveHint": !asks.is_empty() }, "covers": covers });
        if !asks.is_empty() {
            v["ask"] = json!(asks);
        }
        (!acts.is_empty()).then_some(v)
    }

    /// The action a call names, once its arguments fit it.
    fn act(&self, args: &Value) -> Out<&Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        only(name, args, &["action"].iter().chain(act.needs).chain(act.may).copied().collect::<Vec<_>>())?;
        let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty);
        match act.needs.iter().find(|k| empty(&args[**k])) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

/// `outside`: for an assistant that runs without the app.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = reads().into_iter().chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| _ = t.remove("covers"));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn contract() -> Value {
    let mut asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    asks.sort_unstable();
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

/// A sentence for the assistant. Keys of the locale files go through `plain`.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// What went wrong and where to look, for the assistant.
fn plain(app: &App, e: Fault) -> Fault {
    let more = match e.1.as_str() {
        "error.no_request" | "error.no_id" | "error.no_to" => "There is no request with that id. Find ids with `feature_requests_list`.",
        "error.no_evidence" => "There is no evidence with that id. Find ids with `feature_requests_get`, or with `feature_requests_inbox` for proposals.",
        "error.no_proposal" => "There is no proposal with that id. Find ids with `feature_requests_inbox`.",
        "error.no_company" => "There is no company with that id. Find ids with `feature_requests_companies`.",
        "error.no_text" => "There is no text with that id, or its original was deleted. Find ids with `feature_requests_texts`.",
        "error.not_waiting" => "That proposal was handled already. See `feature_requests_inbox` with `show` = handled.",
        "error.not_approved" => "Only an approved proposal can be undone. See `feature_requests_inbox` with `show` = handled.",
        "error.not_discarded" => "Only a discarded proposal can be brought back. See `feature_requests_inbox` with `show` = handled.",
        "error.request_gone" => "The request of that approval was deleted, so there is nothing to undo.",
        "error.reading" => "A text is being read now. Wait for it (`feature_requests_inbox`) or stop it with `stop` of `edit_feature_request_text`.",
        "error.bad_status" => "`status` must be one of: open, review, planned, doing, done, closed.",
        "error.bad_priority" => "`priority` must be one of: must, high, nice, or empty.",
        "error.bad_sort" => "`sort` must be one of: votes, revenue, recent.",
        "error.bad_kind" => "`kind` must be one of: chat, mail, review, meeting, other.",
        "error.no_summary" => "That request has no summary yet. Make one with `summarize`.",
        "error.file_empty" => "No line of `csv` holds a message. It needs a first line with column names, and `columns` can say which one holds the messages.",
        key if key.starts_with("error.") => {
            let said = app.env().texts.t("en", key, &[]);
            let id = key.trim_start_matches("error.no_");
            return Fault(e.0, if said == key { format!("`{id}` must be an id: a whole number the reading tools gave.") } else { said });
        }
        _ => return e,
    };
    Fault(e.0, more.into())
}

/// Amounts are kept in hundredths. The assistant reads them as people write them.
fn whole_money(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match x {
                    Value::Number(n) if k == "revenue" => *x = n.as_i64().map_or(Value::Null, |n| if n % 100 == 0 { json!(n / 100) } else { json!(n as f64 / 100.0) }),
                    Value::Object(b) if k == "revenue" => b.values_mut().for_each(|y| if let Some(n) = y.as_i64() { *y = json!(n as f64 / 100.0) }),
                    _ => whole_money(x),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(whole_money),
        _ => {}
    }
}

type Work = Box<dyn FnOnce(&Arc<App>) -> Out<(String, Value)>>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    work: Work,
}

impl Plan {
    fn stamp(&self) -> Value {
        let mut h = DefaultHasher::new();
        (&self.title, &self.rows).hash(&mut h);
        json!(format!("{:x}", h.finish()))
    }
}

/// Runs as soon as it is called.
fn now(work: impl FnOnce(&Arc<App>) -> Out<(String, Value)> + 'static) -> Out<Plan> {
    Ok(Plan { title: String::new(), rows: vec![], work: Box::new(work) })
}

fn through(method: &'static str, args: Value, said: &'static str) -> Work {
    Box::new(move |app| Ok((said.into(), app.call(method, &args)?)))
}

/// The arguments of a tool with the names the screens use.
fn renamed(args: &Value, names: &[(&str, &str)]) -> Value {
    let mut out = args.clone();
    if let Some(o) = out.as_object_mut() {
        o.remove("action");
        for (from, to) in names {
            if let Some(v) = o.remove(*from) {
                o.insert(to.to_string(), v);
            }
        }
    }
    out
}

fn ask_plan(app: &App, tool: &str, act: &str, args: &Value, lang: &str) -> Out<Plan> {
    let c = app.db()?;
    let texts = app.env().texts;
    let t = |key: &str| texts.t(lang, key, &[]);
    let cur = app.currency();
    let short = |x: &str| clip(&squeeze(x), 600);
    let plan = |title: &str, rows: Vec<(&str, String)>, work: Work| Ok(Plan { title: t(title), rows: rows.into_iter().map(|(k, v)| (t(k), v)).collect(), work });
    match (tool, act) {
        (EDIT_REQUEST, "merge") => {
            let (into, from) = (id(args, "id")?, id(args, "from")?);
            let look = requests::merge_look(&c, into, from)?;
            let mut revenue = money_text(lang, look.revenue, &cur);
            if look.unknown > 0 {
                revenue = format!("{revenue} ({})", texts.t(lang, "card.unknown", &[("n", look.unknown.to_string())]));
            }
            plan("card.merge", vec![("card.goes", look.from), ("card.stays", look.into), ("card.moves", look.moves.to_string()), ("card.votes_after", look.votes.to_string()), ("card.revenue_after", revenue), ("card.note", t("card.no_undo"))],
                through("requests.merge", json!({ "into": into, "from": from }), "Merged."))
        }
        (EDIT_REQUEST, _) => {
            let request = id(args, "id")?;
            let title: String = one(&c, "SELECT title FROM requests WHERE id = ?1", [request], |r| r.get(0))?.ok_or_else(|| user("error.no_request"))?;
            let n = count(&c, "SELECT count(*) FROM evidence WHERE request_id = ?1", [request])?;
            plan("card.delete", vec![("card.request", title), ("card.with_evidence", n.to_string()), ("card.note", t("card.no_undo"))], through("requests.remove", json!({ "id": request }), "Deleted."))
        }
        (EDIT_EVIDENCE, _) => {
            let evidence = id(args, "evidence_id")?;
            let (quote, title): (String, String) = one(&c, "SELECT e.quote, r.title FROM evidence e JOIN requests r ON r.id = e.request_id WHERE e.id = ?1", [evidence], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_evidence"))?;
            plan("card.delete_evidence", vec![("card.quote", short(&quote)), ("card.request", title), ("card.note", t("card.no_undo"))], through("requests.remove_evidence", json!({ "evidence_id": evidence }), "Deleted."))
        }
        (EDIT_TEXT, _) => {
            let text = id(args, "text_id")?;
            let all = inbox::texts(&c)?;
            let row = all.iter().find(|x| x["id"] == text).ok_or_else(|| user("error.no_text"))?;
            let when: String = c.query_row("SELECT strftime('%Y-%m-%d %H:%M', ?1 / 1000, 'unixepoch', 'localtime')", [row["at"].as_i64()], |r| r.get(0))?;
            plan("card.delete_text", vec![("card.kind", t(&format!("kind.{}", s(row, "kind")))), ("card.put_in", when), ("card.start", s(row, "head")), ("card.note", t("card.text_note"))],
                through("inbox.remove_text", json!({ "id": text }), "Deleted. Evidence and proposals from it stay."))
        }
        (EDIT_COMPANY, _) => {
            let company = id(args, "company_id")?;
            let name = companies::remove(&c, company)?;
            plan("card.delete_company", vec![("card.company", name), ("card.note", t("card.no_undo"))], through("companies.remove", json!({ "id": company }), "Deleted."))
        }
        _ => {
            let n = samples::count_all(&c)?;
            if n["on"] != true {
                return Err(tell("There is no example data."));
            }
            plan("card.samples", vec![("card.requests", n["requests"].to_string()), ("card.evidence", n["evidence"].to_string()), ("card.companies", n["companies"].to_string()), ("card.note", t("card.samples_note"))],
                through("samples.remove", json!({}), "Removed the example data."))
        }
    }
}

/// The app waits two minutes for a tool, so a slow summary is left to go on by itself.
fn summarize(app: &Arc<App>, request: i64, save: bool) -> Out<(String, Value)> {
    app.call("requests.summarize", &json!({ "id": request }))?;
    let since = Instant::now();
    while app.summing(request) == Some("busy") {
        if since.elapsed() > Duration::from_secs(105) {
            return Ok(("It takes a while and goes on in the background. Call `feature_requests_get` in a minute; `summary` holds the result.".into(), json!({ "running": true, "saved": false })));
        }
        thread::sleep(Duration::from_millis(200));
    }
    if app.summing(request) == Some("failed") {
        return Err(user("error.summary"));
    }
    let v = if save { requests::keep_summary(app, request)? } else { app.call("requests.get", &json!({ "id": request }))? };
    Ok(("Summed up the evidence. The numbers in `splits` are evidence ids.".into(), json!({ "id": request, "title": v["title"], "summary": v["summary"], "saved": save, "description": v["body"] })))
}

/// Starts reading a text, or the lines of a file. Tells which columns of the file it took.
fn add_text(app: &Arc<App>, args: &Value) -> Out<(String, Value)> {
    let mut takes = renamed(args, &[]);
    let has = |k: &str| !args[k].is_null();
    let mut seen = json!({});
    if has("csv") {
        let mut used = Map::new();
        if let Some(k) = ["text", "person", "company"].into_iter().find(|k| has(k)) {
            return Err(tell(format!("Give either `text` or `csv`: `{k}` goes with `text`. People and companies of a file come from its columns.")));
        }
        let mut look = app.call("inbox.csv", &json!({ "csv": args["csv"] }))?;
        let heads: Vec<String> = look["heads"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        if let Some(columns) = args["columns"].as_object() {
            let mut map = Map::new();
            for (k, name) in columns {
                let name = squeeze(name.as_str().unwrap_or_default());
                let at = heads.iter().position(|h| *h == name).ok_or_else(|| tell(format!("There is no column `{name}`. The first line has: {}", heads.join(", "))))?;
                map.insert(k.clone(), json!(at));
            }
            look = app.call("inbox.csv", &json!({ "csv": args["csv"], "map": map }))?;
        }
        for (k, at) in look["map"].as_object().into_iter().flatten() {
            if let Some(name) = at.as_u64().and_then(|n| heads.get(n as usize)) {
                used.insert(k.clone(), json!(name));
            }
        }
        takes["map"] = look["map"].clone();
        seen = json!({ "columns": used, "bad_money": look["bad_money"], "more_than_300_lines": look["over"] });
    } else if has("columns") {
        return Err(tell("`columns` goes with `csv`."));
    }
    let mut v = inbox::read(app, &takes)?;
    for (k, x) in seen.as_object().into_iter().flatten() {
        v[k] = x.clone();
    }
    let said = if v["already"] == true { "This was read before, so nothing was started. Call again with `again` = true if the user wants it." } else { "Reading started in the background. Look at `feature_requests_inbox` for the proposals." };
    Ok((said.into(), v))
}

fn edit_plan(app: &App, tool: &str, act: &Act, args: &Value, lang: &str) -> Out<Plan> {
    if act.asks {
        return ask_plan(app, tool, act.name, args, lang);
    }
    let plan = |method: &'static str, names: &[(&str, &str)], said: &'static str| Ok(Plan { title: String::new(), rows: vec![], work: through(method, renamed(args, names), said) });
    let name = act.name;
    match (tool, name) {
        (EDIT_REQUEST, "create") => plan("requests.add", &[("description", "body")], "Added."),
        (EDIT_REQUEST, "update") => plan("requests.update", &[("description", "body")], "Changed."),
        (EDIT_REQUEST, "save_summary") => plan("requests.keep_summary", &[], "The summary is in the description."),
        (EDIT_REQUEST, _) => {
            let (request, save) = (id(args, "id")?, yes(args, "save"));
            now(move |app| summarize(app, request, save))
        }
        (EDIT_EVIDENCE, "add") => {
            id(args, "request_id")?;
            plan("requests.add_evidence", &[("request_id", "id")], "Added.")
        }
        (EDIT_EVIDENCE, "update") => plan("requests.update_evidence", &[], "Changed."),
        (EDIT_EVIDENCE, _) => plan("requests.move_evidence", &[], "Moved."),
        (EDIT_INBOX, "approve") => plan("inbox.approve", &[], "Approved. `changes` tells votes and rank before and after."),
        (EDIT_INBOX, "attach") => plan("inbox.attach", &[], "Changed. It still waits for approval."),
        (EDIT_INBOX, "as_new") => plan("inbox.as_new", &[("description", "body")], "Changed. It still waits for approval."),
        (EDIT_INBOX, "discard") => plan("inbox.discard", &[], "Discarded."),
        (EDIT_INBOX, "restore") => plan("inbox.restore", &[], "It waits for approval again."),
        (EDIT_INBOX, "undo") => plan("inbox.undo", &[], "Undone. It waits for approval again."),
        (EDIT_INBOX, _) => plan("inbox.remove_evidence", &[], "Taken off."),
        (EDIT_TEXT, "add") => {
            let args = args.clone();
            now(move |app| add_text(app, &args))
        }
        (EDIT_TEXT, "resume") => {
            id(args, "text_id")?;
            plan("inbox.resume", &[("text_id", "id")], "Reading goes on in the background. Look at `feature_requests_inbox`.")
        }
        (EDIT_TEXT, _) => now(|app| {
            let v = app.call("inbox.stop", &json!({}))?;
            Ok((if v["stopped"] == true { "Stopped. What was found stays in the inbox." } else { "Nothing was being read." }.into(), v))
        }),
        (EDIT_COMPANY, _) => {
            let rows = args["companies"].as_array().cloned().unwrap_or_default();
            now(move |app| {
                let mut c = app.db()?;
                let tx = c.transaction()?;
                let saved = rows.iter().map(|r| companies::save(&tx, r, true)).collect::<Out<Vec<_>>>()?;
                tx.commit()?;
                let all = companies::list(&c)?;
                Ok(("Saved.".into(), json!(all.as_array().into_iter().flatten().filter(|x| saved.contains(&x["id"].as_i64().unwrap_or(0))).collect::<Vec<_>>())))
            })
        }
        _ => now(|app| {
            let v = samples::add(app)?;
            Ok((if v["added"] == true { "Filled in the example data. `text` is an example customer text." } else { "The example data is there already. `text` is an example customer text." }.into(), v))
        }),
    }
}

/// The original of one text. The lines of a file come in parts of about 20,000 letters.
fn original(app: &Arc<App>, text: i64, from: u64) -> Out<(String, Value)> {
    let mut v = app.call("inbox.text", &json!({ "id": text }))?;
    let said = if s(&v, "name").is_empty() { "The original of the text".to_string() } else { s(&v, "name") };
    if let Some(rows) = v["rows"].as_array().cloned() {
        let mut letters = 0;
        let rest: Vec<Value> = rows.into_iter().filter(|r| r["n"].as_u64() >= Some(from)).collect();
        let part: Vec<&Value> = rest.iter().take_while(|r| { let before = letters; letters += s(r, "body").chars().count(); before == 0 || letters <= PASTE }).collect();
        v["next_row"] = rest.get(part.len()).map_or(Value::Null, |r| r["n"].clone());
        v["rows"] = json!(part);
    }
    Ok((said, v))
}

fn read(app: &Arc<App>, name: &str, args: &Value) -> Out<Option<(String, Value)>> {
    let Some(tool) = reads().into_iter().find(|t| t["name"] == name) else { return Ok(None) };
    only(name, args, &tool["inputSchema"]["properties"].as_object().into_iter().flatten().map(|x| x.0.as_str()).collect::<Vec<_>>())?;
    let c = app.db()?;
    let cur = app.currency();
    Ok(Some(match name {
        LIST => {
            if let Some(like) = given(args, "similar_to").filter(|x| !x.is_empty()) {
                let rows = requests::similar(&c, &like, None)?;
                return Ok(Some((format!("{} similar requests", rows.len()), json!({ "rows": rows }))));
            }
            let mut v = requests::list(&c, &json!({ "sort": args["sort"], "status": args["status"], "area": args["area"], "q": args["query"], "limit": args["limit"].as_u64().unwrap_or(20) }))?;
            v["currency"] = json!(cur);
            let meta = app.call("base.meta", &json!({}))?;
            v["areas"] = meta["areas"].clone();
            v["proposals_waiting"] = meta["waiting"].clone();
            v["example_data"] = meta["samples"]["on"].clone();
            (format!("{} of {} requests. `revenue` is per month; `revenue_unknown` companies have none filled in.", v["rows"].as_array().map_or(0, Vec::len), v["total"]), v)
        }
        GET => {
            let mut v = requests::get(app, &c, id(args, "id")?)?;
            v["currency"] = json!(cur);
            (s(&v, "title"), v)
        }
        INBOX => {
            let reading = app.reading().is_some();
            let show = given(args, "show").filter(|x| !x.is_empty()).unwrap_or_else(|| "waiting".into());
            let rows = match show.as_str() {
                "waiting" | "handled" => inbox::list(&c, show == "waiting")?,
                _ => return Err(tell("`show` must be one of: waiting, handled. The texts are in `feature_requests_texts`.")),
            };
            let latest = inbox::texts(&c)?.into_iter().next();
            (format!("{} {show}{}", rows.len(), if reading { ". A text is being read now, so more may come." } else { "" }), json!({ "rows": rows, "reading": reading, "latest_text": latest }))
        }
        TEXTS => {
            if !args["id"].is_null() {
                return original(app, args["id"].as_i64().ok_or_else(|| user("error.no_text"))?, args["from_row"].as_u64().unwrap_or(1)).map(Some);
            }
            if !args["from_row"].is_null() {
                return Err(tell("`from_row` goes with `id`."));
            }
            let rows = inbox::texts(&c)?;
            (format!("{} texts", rows.len()), json!({ "rows": rows, "reading": app.reading().is_some() }))
        }
        _ => {
            if !args["id"].is_null() {
                let mut v = app.call("companies.get", &json!({ "id": args["id"].as_i64().ok_or_else(|| user("error.no_company"))? }))?;
                v["currency"] = json!(cur);
                return Ok(Some((s(&v, "name"), v)));
            }
            let v = companies::list(&c)?;
            (format!("{} companies", v.as_array().map_or(0, Vec::len)), json!({ "currency": cur, "rows": v }))
        }
    }))
}

fn run(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let (said, mut data) = match read(app, name, args)? {
        Some(x) => x,
        None => {
            let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
            let act = edit.act(args)?;
            if outside && (act.asks || act.inside) {
                return Err(tell(format!("`{}` works only in a conversation inside the app", act.name)));
            }
            let plan = edit_plan(app, name, act, args, "en")?;
            if act.asks && stamp != Some(&plan.stamp()) {
                return Err(tell(if stamp.is_some() {
                    "What this would do changed after the user approved it, so nothing was done. Call it again to show a new card."
                } else {
                    "This needs the user's approval on a card in the app. Nothing was done."
                }));
            }
            (plan.work)(app)?
        }
    };
    whole_money(&mut data);
    Ok(json!({ "summary": said, "result": data }))
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| plain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &Arc<App>, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = |lang: &str| -> Out<Plan> {
        let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        edit_plan(app, name, edit.act(args)?, args, lang)
    };
    let stamp = make("en").map(|p| p.stamp()).map_err(|e| plain(app, e))?;
    let plan = make(lang).map_err(|e| plain(app, e))?;
    Ok(json!({ "title": plan.title, "rows": plan.rows.iter().map(|(k, v)| json!({ "label": k, "value": v })).collect::<Vec<_>>(), "stamp": stamp }))
}

