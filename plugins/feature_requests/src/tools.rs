//! What an AI can do here: the same data and actions as the screens, through the same functions. What cannot be taken back comes
//! with a card for the person. The card and the work are one plan, made again when it runs: when the words are no longer the same,
//! nothing runs.
use crate::app::App;
use crate::calc::{clip, money_text, squeeze};
use crate::db::{count, one};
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
    ask: bool,
    /// Needs the app's model, so not for assistants outside the app.
    model: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, ask: false, model: false }
}

const fn asks(name: &'static str, does: &'static str, needs: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &[], ask: true, model: false }
}

struct Edit {
    name: &'static str,
    about: &'static str,
    acts: &'static [Act],
}

const EDITS: [Edit; 4] = [
    Edit {
        name: "edit_feature_request",
        about: "Adds and changes feature requests and their evidence (what a customer said).",
        acts: &[
            act("create", "Adds a request. Look for a similar one first with `feature_requests_list` and `similar_to`.", &["title"], &["description", "area", "evidence"]),
            act("update", "Changes what is given and keeps the rest.", &["id"], &["title", "description", "status", "area"]),
            act("add_evidence", "Adds what one customer said, in their own words.", &["id", "quote"], &["person", "company", "priority"]),
            act("update_evidence", "Corrects one piece of evidence.", &["evidence_id"], &["quote", "person", "company", "priority"]),
            act("move_evidence", "Moves evidence to the request `to`, or into a new request when `to` is left out.", &["evidence_id"], &["to", "title"]),
            Act { name: "summarize", does: "Sums up all evidence of a request: the shared problem, where customers differ, what to ask them. With `save` it goes to the end of the description.", needs: &["id"], may: &["save"], ask: false, model: true },
            asks("merge", "Moves all evidence of `from` into `id` and removes `from`. Cannot be undone.", &["id", "from"]),
            asks("delete", "Deletes a request with its evidence. Cannot be undone.", &["id"]),
            asks("delete_evidence", "Deletes one piece of evidence. Cannot be undone.", &["evidence_id"]),
        ],
    },
    Edit {
        name: "edit_feature_request_inbox",
        about: "Handles the proposals the AI made from customer texts. Approve only what the user told you to approve: show the proposals first and ask.",
        acts: &[
            act("approve", "Puts the evidence into its request, or makes the new request. Returns votes and rank before and after. Can be undone.", &["ids"], &[]),
            act("attach", "Points waiting proposals at the request `to` instead. They still wait for approval.", &["ids", "to"], &[]),
            act("as_new", "Turns waiting proposals into new requests, or changes title and area of ones that are. They still wait for approval.", &["ids"], &["title", "area"]),
            act("discard", "Discards waiting proposals.", &["ids"], &[]),
            act("remove_evidence", "Takes one piece of evidence off a waiting proposal. Taking the last one discards the proposal.", &["quote_id"], &[]),
            act("restore", "Brings discarded proposals back.", &["ids"], &[]),
            act("undo", "Takes back approvals: removes the evidence they added and the requests they made, and the proposals wait again.", &["ids"], &[]),
            asks("delete_text", "Deletes the original of a text that was put in. Evidence and proposals from it stay. Cannot be undone.", &["text_id"]),
        ],
    },
    Edit {
        name: "edit_feature_request_company",
        about: "Keeps the companies and what each pays per month. The revenue order of requests uses these amounts.",
        acts: &[
            act("save", "Adds companies or changes their name and monthly revenue. A name that is known already changes that company.", &["companies"], &[]),
            asks("delete", "Deletes a company that no evidence names. Cannot be undone.", &["company_id"]),
        ],
    },
    Edit {
        name: "feature_requests_samples",
        about: "Made-up example data for trying this out.",
        acts: &[
            act("add", "Fills in 6 requests, 6 companies and their evidence. Returns an example customer text to read with `feature_requests_read_text`.", &[], &[]),
            asks("remove", "Removes the example data. What the user added stays.", &[]),
        ],
    },
];

fn props() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let number = |about: &str| json!({ "type": "integer", "description": about });
    let of = |words: &[&str], about: &str| json!({ "type": "string", "enum": words, "description": about });
    let priority = || of(&PRIORITIES, "must: would leave or cannot work without it. high: costs effort each time. nice: good to have. Empty: unknown.");
    let said = json!({ "quote": text("The customer's own words."), "person": text("Who said it."), "company": text("Their company. A new name adds the company."), "priority": priority() });
    json!({
        "id": number("Id of a request, from `feature_requests_list`."),
        "from": number("Id of the request that goes away."),
        "to": number("Id of the request it goes to."),
        "evidence_id": number("Id of a piece of evidence, from `feature_requests_get`."),
        "quote_id": number("Id of a piece of evidence of a waiting proposal, from `feature_requests_inbox`."),
        "text_id": number("Id of a text, from `feature_requests_inbox` with `show` = texts."),
        "company_id": number("Id of a company, from `feature_requests_companies`."),
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 100, "description": "Ids of proposals, from `feature_requests_inbox`." },
        "title": text("What it should be possible to do, up to 120 letters."),
        "description": text("Up to 5,000 letters."),
        "area": text("Part of the product. Use an existing area when one fits."),
        "status": of(&STATUSES, "open, review (being looked at), planned, doing (in progress), done, closed (will not be built)."),
        "quote": said["quote"], "person": said["person"], "company": said["company"], "priority": said["priority"],
        "evidence": { "type": "array", "maxItems": 50, "description": "What customers said.", "items": { "type": "object", "properties": said, "required": ["quote"], "additionalProperties": false } },
        "save": { "type": "boolean", "description": "Also add the summary to the end of the description." },
        "companies": { "type": "array", "minItems": 1, "maxItems": 200, "items": { "type": "object", "additionalProperties": false, "properties": {
            "id": number("Id of a company, to rename it."), "name": text("Company name."),
            "revenue": { "type": ["number", "null"], "minimum": 0, "description": "Monthly revenue in the currency shown. null: unknown." } } } },
    })
}

fn reads() -> Vec<Value> {
    let tool = |name: &str, about: &str, props: Value, need: &[&str], read_only: bool| {
        json!({ "name": name, "description": about, "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false }, "annotations": { "readOnlyHint": read_only, "destructiveHint": false } })
    };
    let mut status = vec!["active", "all"];
    status.extend(STATUSES);
    vec![
        tool("feature_requests_list", "Feature requests in order, with votes (people who asked), monthly revenue of the companies that asked, how many call it a must, and their rank. For what to build next, call it with both `votes` and `revenue`.",
            json!({ "sort": { "type": "string", "enum": SORTS, "description": "votes (default), revenue, or recent." }, "status": { "type": "string", "enum": status, "description": "active (default) leaves out done and closed." },
                "area": { "type": "string" }, "query": { "type": "string", "description": "Letters in the title or description." }, "similar_to": { "type": "string", "description": "Gives up to 5 requests whose title is like this one instead of the ordered list." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "20 when left out." } }), &[], true),
        tool("feature_requests_get", "One feature request: numbers, description, the AI's summary, all evidence with ids, and history.", json!({ "id": { "type": "integer" } }), &["id"], true),
        tool("feature_requests_inbox", "Proposals the AI made from customer texts, and how far reading has come. `attach` proposals add evidence to an existing request, `new` ones become a request. Nothing counts until it is approved.",
            json!({ "show": { "type": "string", "enum": ["waiting", "handled", "texts"], "description": "waiting (default): proposals to decide on. handled: approved and discarded ones. texts: what was put in and its reading state." } }), &[], true),
        tool("feature_requests_companies", "Companies by monthly revenue, with how many requests each asked for and the one it asked for most.", json!({}), &[], true),
        tool("feature_requests_read_text", "Reads what customers wrote (chats, mails, reviews, meeting notes) and proposes feature requests. It returns at once and goes on in the background: look at `feature_requests_inbox` for the result. Give the original text, not a summary. One text at a time.",
            json!({ "text": { "type": "string", "description": "Up to 20,000 letters." }, "kind": { "type": "string", "enum": KINDS, "description": "chat when left out." },
                "company": { "type": "string", "description": "Only when the whole text is from one company." }, "person": { "type": "string", "description": "Only when the whole text is from one person." },
                "again": { "type": "boolean", "description": "Read a text that was read before once more. Ask the user first." }, "resume": { "type": "integer", "description": "Id of a stopped or failed text to go on with, instead of `text`." },
                "stop": { "type": "boolean", "description": "Stop the reading that goes on. What was found stays." } }), &[], false),
    ]
}

impl Edit {
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !(a.ask || a.model)).collect();
        let all = props();
        let mut takes = Map::new();
        takes.insert("action".into(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }));
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            takes.insert(k.to_string(), all[*k].clone());
        }
        let names = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let lines: Vec<String> = acts
            .iter()
            .map(|a| {
                let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", names(a.needs)) };
                let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", names(a.may)) };
                format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.ask { " The user approves it on a card." } else { "" })
            })
            .collect();
        let asks: Vec<&str> = acts.iter().filter(|a| a.ask).map(|a| a.name).collect();
        let mut v = json!({ "name": self.name, "description": format!("{}\n{}", self.about, lines.join("\n")),
            "inputSchema": { "type": "object", "properties": takes, "required": ["action"], "additionalProperties": false }, "annotations": { "readOnlyHint": false, "destructiveHint": !asks.is_empty() } });
        if !asks.is_empty() {
            v["ask"] = json!(asks);
        }
        (!acts.is_empty()).then_some(v)
    }

    /// The action a call names, once its arguments fit it.
    fn act(&self, args: &Value) -> Out<&Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some(k) = args.as_object().into_iter().flatten().map(|x| x.0.as_str()).find(|k| *k != "action" && !takes.contains(k)) {
            return Err(tell(format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", "))));
        }
        let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty);
        match act.needs.iter().find(|k| empty(&args[**k])) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

/// `outside`: for an assistant that runs without the app.
pub fn list(outside: bool) -> Vec<Value> {
    reads().into_iter().filter(|t| !outside || t["name"] != "feature_requests_read_text").chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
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
        "error.no_text" => "There is no text with that id. Find ids with `feature_requests_inbox` and `show` = texts.",
        "error.not_waiting" => "That proposal was handled already. See `feature_requests_inbox` with `show` = handled.",
        "error.not_approved" => "Only an approved proposal can be undone. See `feature_requests_inbox` with `show` = handled.",
        "error.not_discarded" => "Only a discarded proposal can be brought back. See `feature_requests_inbox` with `show` = handled.",
        "error.request_gone" => "The request of that approval was deleted, so there is nothing to undo.",
        "error.reading" => "A text is being read now. Wait for it (`feature_requests_inbox`) or stop it with `stop`.",
        "error.bad_status" => "`status` must be one of: open, review, planned, doing, done, closed.",
        "error.bad_priority" => "`priority` must be one of: must, high, nice, or empty.",
        "error.bad_sort" => "`sort` must be one of: votes, revenue, recent.",
        "error.bad_kind" => "`kind` must be one of: chat, mail, review, meeting, other.",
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

fn ask_plan(app: &App, act: &str, args: &Value, lang: &str) -> Out<Plan> {
    let c = app.db()?;
    let texts = app.env().texts;
    let t = |key: &str| texts.t(lang, key, &[]);
    let cur = app.currency();
    let short = |x: &str| clip(&squeeze(x), 600);
    let plan = |title: &str, rows: Vec<(&str, String)>, work: Work| Ok(Plan { title: t(title), rows: rows.into_iter().map(|(k, v)| (t(k), v)).collect(), work });
    match act {
        "merge" => {
            let (into, from) = (id(args, "id")?, id(args, "from")?);
            let look = requests::merge_look(&c, into, from)?;
            let mut revenue = money_text(lang, look.revenue, &cur);
            if look.unknown > 0 {
                revenue = format!("{revenue} ({})", texts.t(lang, "card.unknown", &[("n", look.unknown.to_string())]));
            }
            plan("card.merge", vec![("card.goes", look.from), ("card.stays", look.into), ("card.moves", look.moves.to_string()), ("card.votes_after", look.votes.to_string()), ("card.revenue_after", revenue), ("card.note", t("card.no_undo"))],
                through("requests.merge", json!({ "into": into, "from": from }), "Merged."))
        }
        "delete" => {
            let request = id(args, "id")?;
            let title: String = one(&c, "SELECT title FROM requests WHERE id = ?1", [request], |r| r.get(0))?.ok_or_else(|| user("error.no_request"))?;
            let n = count(&c, "SELECT count(*) FROM evidence WHERE request_id = ?1", [request])?;
            plan("card.delete", vec![("card.request", title), ("card.with_evidence", n.to_string()), ("card.note", t("card.no_undo"))], through("requests.remove", json!({ "id": request }), "Deleted."))
        }
        "delete_evidence" => {
            let evidence = id(args, "evidence_id")?;
            let (quote, title): (String, String) = one(&c, "SELECT e.quote, r.title FROM evidence e JOIN requests r ON r.id = e.request_id WHERE e.id = ?1", [evidence], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_evidence"))?;
            plan("card.delete_evidence", vec![("card.quote", short(&quote)), ("card.request", title), ("card.note", t("card.no_undo"))], through("requests.remove_evidence", json!({ "evidence_id": evidence }), "Deleted."))
        }
        "delete_text" => {
            let text = id(args, "text_id")?;
            let all = inbox::texts(&c)?;
            let row = all.iter().find(|x| x["id"] == text).ok_or_else(|| user("error.no_text"))?;
            let when: String = c.query_row("SELECT strftime('%Y-%m-%d %H:%M', ?1 / 1000, 'unixepoch', 'localtime')", [row["at"].as_i64()], |r| r.get(0))?;
            plan("card.delete_text", vec![("card.kind", t(&format!("kind.{}", s(row, "kind")))), ("card.put_in", when), ("card.start", s(row, "head")), ("card.note", t("card.text_note"))],
                through("inbox.remove_text", json!({ "id": text }), "Deleted. Evidence and proposals from it stay."))
        }
        "delete_company" => {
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

fn edit_plan(app: &App, tool: &str, act: &Act, args: &Value, lang: &str) -> Out<Plan> {
    if act.ask {
        return ask_plan(app, if tool == "edit_feature_request_company" { "delete_company" } else { act.name }, args, lang);
    }
    let plan = |method: &'static str, names: &[(&str, &str)], said: &'static str| Ok(Plan { title: String::new(), rows: vec![], work: through(method, renamed(args, names), said) });
    let name = act.name;
    match (tool, name) {
        ("edit_feature_request", "create") => plan("requests.add", &[("description", "body")], "Added."),
        ("edit_feature_request", "update") => plan("requests.update", &[("description", "body")], "Changed."),
        ("edit_feature_request", "add_evidence") => plan("requests.add_evidence", &[], "Added."),
        ("edit_feature_request", "update_evidence") => plan("requests.update_evidence", &[], "Changed."),
        ("edit_feature_request", "move_evidence") => plan("requests.move_evidence", &[], "Moved."),
        ("edit_feature_request", _) => {
            let (request, save) = (id(args, "id")?, yes(args, "save"));
            now(move |app| summarize(app, request, save))
        }
        ("edit_feature_request_inbox", "approve") => plan("inbox.approve", &[], "Approved. `changes` tells votes and rank before and after."),
        ("edit_feature_request_inbox", "attach") => plan("inbox.attach", &[], "Changed. It still waits for approval."),
        ("edit_feature_request_inbox", "as_new") => plan("inbox.as_new", &[], "Changed. It still waits for approval."),
        ("edit_feature_request_inbox", "discard") => plan("inbox.discard", &[], "Discarded."),
        ("edit_feature_request_inbox", "restore") => plan("inbox.restore", &[], "It waits for approval again."),
        ("edit_feature_request_inbox", "undo") => plan("inbox.undo", &[], "Undone. It waits for approval again."),
        ("edit_feature_request_inbox", _) => plan("inbox.remove_evidence", &[], "Taken off."),
        ("edit_feature_request_company", _) => {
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

fn read(app: &Arc<App>, name: &str, args: &Value) -> Out<Option<(String, Value)>> {
    let c = app.db()?;
    let cur = app.currency();
    Ok(Some(match name {
        "feature_requests_list" => {
            if let Some(like) = given(args, "similar_to").filter(|x| !x.is_empty()) {
                let rows = requests::similar(&c, &like, None)?;
                return Ok(Some((format!("{} similar requests", rows.len()), json!({ "rows": rows }))));
            }
            let mut v = requests::list(&c, &json!({ "sort": args["sort"], "status": args["status"], "area": args["area"], "q": args["query"], "limit": args["limit"].as_u64().unwrap_or(20) }))?;
            v["currency"] = json!(cur);
            v["areas"] = json!(requests::areas(&c)?);
            (format!("{} of {} requests. `revenue` is per month; `revenue_unknown` companies have none filled in.", v["rows"].as_array().map_or(0, Vec::len), v["total"]), v)
        }
        "feature_requests_get" => {
            let mut v = requests::get(app, &c, id(args, "id")?)?;
            v["currency"] = json!(cur);
            (s(&v, "title"), v)
        }
        "feature_requests_inbox" => {
            let reading = app.reading().is_some();
            let show = given(args, "show").filter(|x| !x.is_empty()).unwrap_or_else(|| "waiting".into());
            let rows = match show.as_str() {
                "waiting" | "handled" => inbox::list(&c, show == "waiting")?,
                "texts" => inbox::texts(&c)?,
                _ => return Err(tell("`show` must be one of: waiting, handled, texts")),
            };
            let latest = inbox::texts(&c)?.into_iter().next();
            (format!("{} {show}{}", rows.len(), if reading { ". A text is being read now, so more may come." } else { "" }), json!({ "rows": rows, "reading": reading, "latest_text": latest }))
        }
        "feature_requests_companies" => {
            let v = companies::list(&c)?;
            (format!("{} companies", v.as_array().map_or(0, Vec::len)), json!({ "currency": cur, "rows": v }))
        }
        "feature_requests_read_text" => {
            if yes(args, "stop") {
                let v = app.call("inbox.stop", &json!({}))?;
                return Ok(Some((if v["stopped"] == true { "Stopped. What was found stays in the inbox." } else { "Nothing was being read." }.into(), v)));
            }
            if args["resume"].is_i64() {
                return Ok(Some(("Reading goes on in the background. Look at `feature_requests_inbox`.".into(), app.call("inbox.resume", &json!({ "id": args["resume"] }))?)));
            }
            let v = inbox::read(app, &json!({ "text": args["text"], "kind": args["kind"], "company": args["company"], "person": args["person"], "again": args["again"] }))?;
            (if v["already"] == true { "This text was read before, so nothing was started. Call again with `again` = true if the user wants it." } else { "Reading started in the background. Look at `feature_requests_inbox` for the proposals." }.into(), v)
        }
        _ => return Ok(None),
    }))
}

fn run(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if outside && name == "feature_requests_read_text" {
        return Err(tell("Reading a text works only in a conversation inside the app"));
    }
    let (said, mut data) = match read(app, name, args)? {
        Some(x) => x,
        None => {
            let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
            let act = edit.act(args)?;
            if outside && (act.ask || act.model) {
                return Err(tell(format!("`{}` works only in a conversation inside the app", act.name)));
            }
            let plan = edit_plan(app, name, act, args, "en")?;
            if act.ask && stamp != Some(&plan.stamp()) {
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

