//! What an assistant can do here: the same data and actions as the screen, through the same functions. What cannot be taken back or
//! decides about a report shows a card first. The card is made by doing the work and undoing it; when the work is asked for again and
//! what it touches is no longer what the card showed, it is undone as well.
use crate::app::{Act, App, Env};
use crate::model::{self, Data, Expense, METHODS, POLICIES};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::state::{self, View};
use crate::{dates, db, expenses, export, journal, limits, lines, money, reports, review, sample, setup, words};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const MOST: usize = 100;
/// Names written out on a card.
const NAMED: usize = 5;
const PREFIX: &str = "expense_report_";

struct Action {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Action {
    Action { name, does, needs, may }
}

struct Tool {
    name: &'static str,
    about: &'static str,
    actions: &'static [Action],
    /// Actions a person approves on a card.
    asks: &'static [&'static str],
}

const EXPENSE_FIELDS: [&str; 22] = [
    "amount",
    "currency",
    "rate",
    "vat",
    "shop",
    "biz_no",
    "kind",
    "address",
    "date",
    "time",
    "method",
    "last4",
    "person",
    "category",
    "memo",
    "attendees",
    "share_mode",
    "shares",
    "refund",
    "refund_manual",
    "report",
    "remember",
];

const EDITS: [Tool; 5] = [
    Tool {
        name: "edit_expenses",
        about: "Changes expenses and turns card lines into expenses. Approved expenses cannot be changed.",
        actions: &[
            act("edit", "Changes the given fields of one expense. `rev` is the one you read; when it is old, nothing changes and the values of now come back.", &["id", "rev", "fields"], &[]),
            act("edit_many", "Sets category, memo, method, attendees or refund on many expenses.", &["ids", "fields"], &[]),
            act("split", "Splits one expense. `rows` are the parts from the second on; the first keeps the rest, and gets the category in `first` when there is one.", &["id", "rev", "rows"], &["first"]),
            act("merge", "Merges `b` into `a`; the other goes to the trash. `take` names the fields to take from `a` or `b`. A card expense keeps its amount, shop and date.", &["a", "b"], &["take"]),
            act("not_same", "Marks two expenses as not the same one.", &["a", "b"], &[]),
            act("convert_lines", "Turns card lines into expenses.", &["ids"], &["category", "person"]),
            act("save_rule", "Fills category and memo for new expenses of a shop. `existing` also fills empty fields of expenses not handed in yet.", &["shop"], &["category", "memo", "existing"]),
            act("trash", "Moves expenses that are not handed in to the trash.", &["ids"], &[]),
            act("restore", "Takes expenses out of the trash.", &["ids"], &[]),
        ],
        asks: &["split", "merge"],
    },
    Tool {
        name: "edit_reports",
        about: "Makes and fills expense reports. Only drafts can be changed.",
        actions: &[
            act("create", "Makes a draft with the given expenses.", &[], &["expenses", "title", "submitter", "approver"]),
            act("edit", "Changes title, submitter, approver or the extra fields (`extra`: field id to text).", &["id", "rev"], &["title", "submitter", "approver", "extra"]),
            act("put", "Puts expenses that are in no report into a draft.", &["id", "ids"], &[]),
            act("take", "Takes expenses out of a draft.", &["id", "ids"], &[]),
            act("comment", "Adds a comment.", &["id", "text"], &[]),
        ],
        asks: &[],
    },
    Tool {
        name: "decide_reports",
        about: "Moves reports between draft, review and approved.",
        actions: &[
            act("submit", "Hands in a draft.", &["id"], &[]),
            act("recall", "Takes a report in review back to draft.", &["id"], &[]),
            act("approve", "Approves reports in review.", &["ids"], &[]),
            act("return", "Gives a whole report in review back with a reason.", &["id", "reason"], &[]),
            act("return_part", "Gives some expenses (`ids`) of a report in review back; they move to a new draft.", &["id", "ids", "reason"], &[]),
            act("reopen", "Undoes an approval.", &["id"], &[]),
        ],
        asks: &["submit", "recall", "approve", "return", "return_part", "reopen"],
    },
    Tool {
        name: "edit_policy",
        about: "Changes categories, rules, people, cards, forms and accounts. Read them with expense_report_status first.",
        actions: &[
            act("category", "Adds a category, or changes one with `id` and `rev`.", &["fields"], &["id", "rev"]),
            act("common", "Changes the common rules and what stops a report. `fields` has the rules to change as status gives them, such as {\"max\": {\"on\": true, \"amount\": 500000}}.", &["rev", "fields"], &[]),
            act("extra_field", "Adds or changes an extra field of reports: label, kind (text, choice, date, long), required, hint, options, initial.", &["fields"], &["id"]),
            act("person", "Adds or changes a person: name, team, inside.", &["fields"], &["id"]),
            act("card", "Names a card by its last four digits: last4, name, kind (personal_corp, corp, personal_card, other_card), person.", &["fields"], &[]),
            act("form", "Adds or changes an export form: unit (expense, report), name, columns.", &["fields"], &["id"]),
            act("settings", "Changes base_currency, vat_rate, title_form or accounts ({\"corp\": {\"code\", \"name\"}}).", &["fields"], &[]),
        ],
        asks: &["category", "common", "extra_field", "person", "card", "form", "settings"],
    },
    Tool {
        name: "delete",
        about: "Deletes for good.",
        actions: &[
            act("expenses", "Expenses that are in the trash.", &["ids"], &[]),
            act("reports", "Drafts. Their expenses stay.", &["ids"], &[]),
            act("lines", "Card lines that are no expense yet.", &["ids"], &[]),
            act("category", "A category and those below it.", &["id"], &[]),
            act("person", "A person. One that expenses name is only taken off the list.", &["id"], &[]),
            act("sample", "All of the made-up sample.", &[], &[]),
            act("rule", "A rule that fills in for a shop.", &["id"], &[]),
            act("extra_field", "An extra field of reports.", &["id"], &[]),
            act("form", "An export form.", &["id"], &[]),
            act("card", "The name of a card.", &["last4"], &[]),
        ],
        asks: &["expenses", "reports", "lines", "category", "person", "sample", "rule", "extra_field", "form", "card"],
    },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// Keys of the screen's messages as English.
fn in_english(env: &Env, e: Fault) -> Fault {
    if e.1.starts_with("error.") { tell(format!("{} ({})", env.texts.t("en", &e.1, &[]), e.1)) } else { e }
}

// ---------- the list ----------

const MONEY: &str = "Integer of the smallest unit of the currency: 12000 for 12,000 won, 1250 for 12.50 dollars.";

fn expense_schema() -> Map<String, Value> {
    let ids = |about: &str| json!({ "type": "array", "items": { "type": "integer" }, "maxItems": MOST, "description": about });
    let text = |about: &str| json!({ "type": "string", "description": about });
    let all = json!({
        "amount": { "type": "integer", "minimum": 1, "description": MONEY }, "currency": text("Three letters. The currency of the books when left out."),
        "rate": text("Decimal text. Looked up by date for another currency when left out."), "vat": { "type": "integer", "description": "Tax inside the amount. Worked out when left out." },
        "shop": text("Name of the shop."), "biz_no": text("Business number."), "kind": text("Trade of the shop."), "address": text("Address."), "date": text("YYYY-MM-DD"), "time": text("HH:MM or empty."),
        "method": { "type": "string", "enum": METHODS }, "last4": text("Last four digits of the card."), "person": { "type": "integer", "description": "Who paid. The user when left out." },
        "category": { "type": ["integer", "null"], "description": "Id from expense_report_status." }, "memo": text("Up to 200 letters."), "attendees": ids("Ids of people. Who paid is always one of them."),
        "share_mode": { "type": "string", "enum": ["equal", "manual"] }, "shares": { "type": "array", "items": { "type": "integer" }, "description": "With manual: one amount for each attendee, in the same order." },
        "refund": { "type": "boolean", "description": "Whether it is paid back to the person." }, "refund_manual": { "type": ["integer", "null"], "description": "Less than what the limits allow; null to work it out." },
        "report": { "type": ["integer", "null"], "description": "Draft to put it in; null takes it out." }, "remember": { "type": "boolean", "description": "Fill the same category and memo for this shop from now on." }
    });
    let Value::Object(all) = all else { return Map::new() };
    all
}

fn property(tool: &str, key: &str) -> Value {
    let ids = |about: &str| json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": about });
    match key {
        "id" => json!({ "type": "integer", "description": "Id of the one to change." }),
        "ids" => ids("Ids, from expense_report_find."),
        "expenses" => ids("Ids of expenses."),
        "rev" => json!({ "type": "integer", "description": "The rev you read." }),
        "a" | "b" => json!({ "type": "integer", "description": "Id of an expense." }),
        "take" => json!({ "type": "object", "additionalProperties": { "type": "string", "enum": ["a", "b"] } }),
        "first" => json!({ "type": "object", "additionalProperties": false, "required": ["category"], "properties": { "category": { "type": ["integer", "null"] } }, "description": "The first part of a split." }),
        "rows" => json!({ "type": "array", "minItems": 1, "maxItems": 19, "items": { "type": "object", "required": ["amount"], "additionalProperties": false,
            "properties": { "category": { "type": ["integer", "null"] }, "amount": { "type": "integer", "minimum": 1, "description": MONEY } } } }),
        "fields" if tool == "edit_expenses" => json!({ "type": "object", "properties": expense_schema(), "additionalProperties": false }),
        "fields" => json!({ "type": "object", "description": format!("What to set. For a category: parent (id, for a new one), name, code, on, limit_kind (none, each, day, month), limit, from and to (HH:MM, both or both empty), no_deduct, need_others, need_memo, memo_hint, receipt (common, need, none), children (true copies its rules to those below it). Amounts: {MONEY}") }),
        "extra" => json!({ "type": "object", "additionalProperties": { "type": "string" } }),
        "category" | "person" => json!({ "type": "integer", "description": "Id from expense_report_status." }),
        "existing" => json!({ "type": "boolean" }),
        _ => json!({ "type": "string" }),
    }
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let tool = |name: &str, about: &str, read_only: bool, input: Value| json!({ "name": format!("{PREFIX}{name}"), "description": about, "annotations": { "readOnlyHint": read_only }, "inputSchema": input });
    let integer = |about: &str| json!({ "type": "integer", "description": about });
    let day = json!({ "type": "string", "description": "YYYY-MM-DD" });
    let mut row = expense_schema();
    row.remove("remember");
    row.insert("approval_no".into(), json!({ "type": "string", "description": "For card lines." }));
    row.insert("issuer".into(), json!({ "type": "string", "description": "Card company, for card lines." }));
    let mut out = vec![
        tool(
            "find",
            "Finds expenses, card lines or reports, the newest first, at most 100. Expenses come with the rules they break and what looks odd. Amounts are integers of the smallest unit of their currency.",
            true,
            schema(
                json!({ "what": { "type": "string", "enum": ["expenses", "lines", "reports"] }, "text": { "type": "string", "description": "In the shop, memo or title." }, "from": day, "to": day,
                    "state": { "type": "string", "enum": ["loose", "draft", "review", "approved", "trash", "open", "converted", "canceled", "orphan"], "description": "loose: in no report. The last four are for card lines. The trash is only searched with `trash`." },
                    "category": integer("Id. Those below it count too."), "method": { "type": "string", "enum": METHODS }, "person": integer("Who paid."), "report": integer("Id of a report."),
                    "refund": { "type": "boolean" }, "broken": { "type": "boolean", "description": "true: only those that break a rule. false: only those that do not." }, "skip": integer("How many to leave out from the start.") }),
                &["what"],
            ),
        ),
        tool(
            "get",
            "Everything about one expense or one report: all values, history, comments and entries for the books.",
            true,
            schema(json!({ "expense": integer("Id of an expense."), "report": integer("Id of a report.") }), &[]),
        ),
        tool(
            "status",
            "Categories with their rules, common rules, people, cards, rules for shops, extra fields, export forms, accounts and sums by state. With `category`, also how much of its limit a person has used on the day or in the month of `on`.",
            true,
            schema(json!({ "category": integer("Id of a category."), "person": integer("Id. The user when left out."), "on": day }), &[]),
        ),
        tool(
            "add_expenses",
            "Adds 1 to 100 expenses, or lines of a card statement with `to`: cards. Use it for receipts you have seen too: give their values. Pictures can only be attached on the screen; tell the user. All or none are added.",
            false,
            schema(
                json!({ "to": { "type": "string", "enum": ["expenses", "cards"] }, "rows": { "type": "array", "minItems": 1, "maxItems": MOST, "items": { "type": "object", "properties": row, "required": ["amount", "shop", "date"], "additionalProperties": false } } }),
                &["rows"],
            ),
        ),
        tool("review", "Checks the expenses of one report, or of all reports in review: which can be approved, which need a look, why, and what to ask. Approves nothing.", false, schema(json!({ "report": integer("Id of a report.") }), &[])),
        tool(
            "export",
            "Saves Excel or CSV files in the downloads: journal (entries for the books), purchase (ledger of purchases), or forms by id from status. Without ids, the approved expenses not exported yet. Entries without a category or code are told first; then call again with leave_missing or keep_missing. A PDF of a report can only be made with the button on the screen.",
            false,
            schema(
                json!({ "what": { "type": "array", "minItems": 1, "items": { "type": ["string", "integer"] }, "description": "\"journal\", \"purchase\" or ids of forms." }, "format": { "type": "string", "enum": ["xlsx", "csv", "pdf"] },
                    "expenses": { "type": "array", "items": { "type": "integer" } }, "reports": { "type": "array", "items": { "type": "integer" } }, "leave_missing": { "type": "boolean" }, "keep_missing": { "type": "boolean" } }),
                &["what"],
            ),
        ),
        tool("load_sample", "Adds made-up expenses, card lines and reports to look around with. They can be deleted together.", false, schema(json!({}), &[])),
    ];
    out.extend(EDITS.iter().filter_map(|t| edit_tool(t, outside)));
    out
}

fn edit_tool(t: &Tool, outside: bool) -> Option<Value> {
    let actions: Vec<&Action> = t.actions.iter().filter(|a| !outside || !t.asks.contains(&a.name)).collect();
    if actions.is_empty() {
        return None;
    }
    let names = |all: &[&str]| all.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Action| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", names(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May have {}.", names(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if t.asks.contains(&a.name) { " The user approves it on a card." } else { "" })
    };
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": actions.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in actions.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), property(t.name, k));
    }
    let asking: Vec<&str> = actions.iter().map(|a| a.name).filter(|n| t.asks.contains(n)).collect();
    let mut out = json!({ "name": format!("{PREFIX}{}", t.name), "description": format!("{}\n{}", t.about, actions.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        out["ask"] = json!(asking);
    }
    Some(out)
}

// ---------- reading ----------

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn name_of(d: &Data, id: i64) -> &str {
    d.person(id).map_or("", |p| &p.name)
}

fn brief(a: &Act<'_>, v: &View, e: &Expense) -> Value {
    let (d, calc) = (&v.d, v.calc(e.id));
    let (broken, odd) = review::reasons(a, d, e, &calc);
    json!({ "id": e.id, "rev": e.rev, "state": d.state(e), "report": e.report, "shop": e.shop, "kind": e.kind, "amount": e.amount, "currency": e.currency, "base": e.base, "date": e.date, "time": e.time,
        "method": e.method, "person": name_of(d, e.person), "category": e.category, "category_name": d.category_name(e), "memo": e.memo, "people": e.attendees.len(), "refund_amount": calc.refund,
        "receipts": e.receipts.len(), "broken": broken, "odd": odd, "sample": e.sample })
}

fn find(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let text = |k: &str| args[k].as_str().unwrap_or_default().trim().to_string();
    for k in ["from", "to"] {
        if !text(k).is_empty() && dates::parse(&text(k)).is_none() {
            return Err(tell(format!("`{k}` must be a day as YYYY-MM-DD")));
        }
    }
    let (from, to, state, wanted) = (text("from"), text("to"), text("state"), words::fold(&text("text")));
    let in_days = |day: &str| (from.is_empty() || day >= from.as_str()) && (to.is_empty() || day <= to.as_str());
    let has_text = |all: &[&str]| wanted.is_empty() || all.iter().any(|t| words::fold(t).contains(&wanted));
    let number = |k: &str| args[k].as_i64();
    let mut found: Vec<Value> = match text("what").as_str() {
        "expenses" => {
            let fits = |e: &&Expense| {
                let s = d.state(e);
                (if state.is_empty() { s != "trash" } else { s == state })
                    && in_days(&e.date)
                    && has_text(&[&e.shop, &e.memo])
                    && number("category").is_none_or(|c| e.category.is_some_and(|x| x == c || d.category(x).is_some_and(|x| x.parent == Some(c))))
                    && args["method"].as_str().is_none_or(|m| m == e.method)
                    && number("person").is_none_or(|p| p == e.person)
                    && number("report").is_none_or(|r| e.report == Some(r))
                    && args["refund"].as_bool().is_none_or(|r| r == e.refund)
                    && args["broken"].as_bool().is_none_or(|b| b != v.calc(e.id).violations.is_empty())
            };
            d.expenses.iter().filter(fits).map(|e| brief(a, &v, e)).collect()
        }
        "lines" => state::lines(d)
            .into_iter()
            .filter(|l| {
                (state.is_empty() || l["state"] == state.as_str())
                    && in_days(l["date"].as_str().unwrap_or_default())
                    && has_text(&[l["shop"].as_str().unwrap_or_default()])
                    && number("person").is_none_or(|p| l["person"] == p)
            })
            .collect(),
        "reports" => state::reports(a, &v)?
            .into_iter()
            .filter(|r| {
                let day = r["submitted_on"].as_str().or(r["to"].as_str()).unwrap_or_default();
                (state.is_empty() || r["state"] == state.as_str())
                    && ((from.is_empty() && to.is_empty()) || (!day.is_empty() && in_days(day)))
                    && has_text(&[r["title"].as_str().unwrap_or_default(), r["submitter"].as_str().unwrap_or_default()])
                    && args["broken"].as_bool().is_none_or(|b| b == (r["violations"].as_i64() > Some(0)))
            })
            .collect(),
        _ => return Err(tell("`what` must be expenses, lines or reports")),
    };
    let count = found.len();
    let skip = usize::try_from(number("skip").unwrap_or(0)).unwrap_or(0).min(count);
    found = found.into_iter().skip(skip).take(MOST).collect();
    let more = count - skip - found.len();
    done(format!("{count} found.{}", if more > 0 { format!(" {more} more after these; use skip.") } else { String::new() }), json!({ "count": count, "base_currency": d.base, "found": found }))
}

fn get(a: &Act<'_>, args: &Value) -> Rpc {
    if let Some(id) = args["report"].as_i64() {
        let mut out = reports::get(a, &json!({ "id": id }))?;
        let v = View::load(a)?;
        out["expenses"] = v.d.of_report(id).iter().map(|e| brief(a, &v, e)).collect();
        out["entries"] = journal::list(a, &json!({ "report": id }))?["rows"].clone();
        return done(format!("Report {id}."), out);
    }
    let id = args["expense"].as_i64().ok_or_else(|| tell("Give `expense` or `report`"))?;
    let v = View::load(a)?;
    let e = v.d.expense(id).ok_or_else(|| tell(format!("No expense {id}.")))?;
    let history = db::all(a.c, "SELECT at, who, what, field, before, after FROM history WHERE expense = ?1 ORDER BY id DESC LIMIT 200", [id], |r| {
        Ok(json!({ "at": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?, "field": r.get::<_, String>(3)?, "before": r.get::<_, String>(4)?, "after": r.get::<_, String>(5)? }))
    })?;
    let (broken, odd) = review::reasons(a, &v.d, e, &v.calc(id));
    let entry = (v.d.state(e) == "approved").then(|| journal::json(&v.d, &journal::entry(&v.d, e)));
    done(format!("Expense {id}."), json!({ "expense": v.expense(e), "broken": broken, "odd": odd, "history": history, "entry": entry }))
}

fn status(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let mut sums: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for e in &d.expenses {
        let s = sums.entry(d.state(e)).or_default();
        s.0 += 1;
        s.1 += e.base;
    }
    let usage = if args["category"].is_null() { Value::Null } else { setup::usage(a, args)? };
    let mut settings = state::settings(d);
    settings["currencies"] = Value::Null;
    done(
        "What is set.",
        json!({ "today": d.today, "settings": settings, "categories": state::categories(d), "policy": state::policy(d), "people": state::people(d),
            "cards": d.cards.iter().map(card_json).collect::<Vec<_>>(), "rules": d.rules.iter().map(|r| json!({ "id": r.id, "shop": r.shop, "category": r.category, "memo": r.memo })).collect::<Vec<_>>(),
            "extra_fields": setup::fields(a.c)?, "forms": setup::forms(a.c)?, "usage": usage,
            "open_lines": state::lines(d).iter().filter(|l| l["state"] == "open").count(),
            "expenses": sums.iter().map(|(k, (n, sum))| (k.to_string(), json!({ "count": n, "sum": sum }))).collect::<Map<_, _>>() }),
    )
}

fn card_json(c: &model::Card) -> Value {
    json!({ "last4": c.last4, "name": c.name, "kind": c.kind, "person": c.person })
}

// ---------- adding ----------

fn add_expenses(app: &App, args: &Value) -> Rpc {
    let rows = args["rows"].as_array().filter(|r| !r.is_empty() && r.len() <= MOST).ok_or_else(|| tell(format!("`rows` must hold 1 to {MOST} expenses")))?;
    let base = app.read(|a| Ok(a.data()?.base))?;
    let currency = |r: &Value| r["currency"].as_str().map_or_else(|| base.clone(), str::to_uppercase);
    if args["to"] == "cards" {
        let text = |n: &Value, digits: u32| n.as_i64().map_or(Value::Null, |n| json!(money::plain_text(n, digits)));
        let as_texts = rows.iter().map(|r| {
            let mut r = r.clone();
            let digits = money::digits(&currency(&r)).unwrap_or(2);
            r["amount"] = text(&r["amount"], digits);
            r["vat"] = text(&r["vat"], digits);
            r["person"] = Value::Null;
            r
        });
        let given = json!({ "to": "cards", "rows": as_texts.collect::<Vec<_>>() });
        let checked = lines::check(app, &given)?;
        if let Some(e) = checked["errors"].as_array().and_then(|e| e.first()) {
            return Err(tell(format!("Row {}: {} ({}). Nothing was added.", e["row"].as_i64().unwrap_or(0) + 1, app.env().texts.t("en", e["key"].as_str().unwrap_or_default(), &[]), e["field"].as_str().unwrap_or_default())));
        }
        let out = lines::save(app, "ai", &given)?;
        return done(format!("{} card lines added, {} were there already.", out["added"], out["known"]), out);
    }
    let abroad = rows.iter().filter(|r| r["rate"].is_null() && currency(r) != base).filter_map(|r| Some((currency(r), r["date"].as_str()?.to_string())));
    let rates = crate::rates::of_days(app, abroad.collect::<Vec<_>>())?;
    let env = app.env();
    let out = app.act("ai", |a| {
        let mut ids = vec![];
        for (n, r) in rows.iter().enumerate() {
            let mut one = only(r, &EXPENSE_FIELDS);
            if let Some(rate) = rates.get(&(currency(r), r["date"].as_str().unwrap_or_default().to_string())).filter(|_| r["rate"].is_null()) {
                one["rate"] = json!(rate);
            }
            let saved = expenses::save(a, &one).map_err(|e| tell(format!("Row {}: {}. Nothing was added.", n + 1, in_english(&env, e).1)))?;
            ids.push(saved["id"].clone());
        }
        let v = View::load(a)?;
        let added: Vec<Value> = ids.iter().filter_map(|id| v.d.expense(id.as_i64()?)).map(|e| brief(a, &v, e)).collect();
        Ok(json!({ "ids": ids, "added": added }))
    })?;
    done(format!("{} expenses added. Pictures of receipts can be attached on the screen.", rows.len()), out)
}

fn only(v: &Value, keys: &[&str]) -> Value {
    Value::Object(v.as_object().into_iter().flatten().filter(|(k, _)| keys.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn export(app: &App, args: &Value, outside: bool) -> Rpc {
    if args["format"] == "pdf" {
        return Err(tell("A PDF is drawn by the screen. Ask the user to open the report and press its PDF button."));
    }
    let out = app.act("ai", |a| export::make(a, args))?;
    let missing = out["missing"].as_array().map_or(0, Vec::len);
    let files: Vec<&str> = out["files"].as_array().into_iter().flatten().filter_map(|f| f["file"].as_str()).collect();
    if files.is_empty() {
        return done(format!("Nothing was saved: {missing} entries have no category or code. Ask the user, then use leave_missing or keep_missing."), json!({ "missing": out["missing"] }));
    }
    app.act("ai", |a| export::done(a, &out))?;
    let names: Vec<&str> = out["files"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str()).collect();
    let mut result = json!({ "names": names, "missing": out["missing"], "exported_before": out["again"] });
    if outside {
        let data = app.env().data;
        result["paths"] = files.iter().map(|f| data.join(f).to_string_lossy().into_owned()).collect();
    }
    let mut answer = done(format!("Saved: {}.", names.join(", ")), result)?;
    answer["files"] = json!(files);
    Ok(answer)
}

// ---------- changing ----------

struct Done {
    said: String,
    result: Value,
    title: &'static str,
    rows: Vec<(String, String)>,
    /// What it touched, as it was before.
    seen: Value,
}

fn plain(said: impl Into<String>, result: Value) -> Done {
    Done { said: said.into(), result, title: "", rows: vec![], seen: Value::Null }
}

/// Up to five names, one on each line.
fn some_of(a: &Act<'_>, all: &[String]) -> String {
    let mut out: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        out.push(a.env.t("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    out.join("\n")
}

fn needed(ids: Vec<i64>, key: &str) -> Out<Vec<i64>> {
    if ids.is_empty() || ids.len() > MOST { Err(tell(format!("`{key}` must hold 1 to {MOST} ids"))) } else { Ok(ids) }
}

fn edit_expenses(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    let v = View::load(a)?;
    let d = &v.d;
    let fields = only(&args["fields"], &EXPENSE_FIELDS);
    let line = |e: &Expense| format!("{} {} {}", e.date, e.shop, a.env.money_with(e.amount, &e.currency));
    let find = |k: &str| args[k].as_i64().and_then(|id| d.expense(id)).ok_or_else(|| tell(format!("No expense with the id in `{k}`")));
    Ok(match action {
        "edit" => {
            let mut all = fields;
            all["id"] = args["id"].clone();
            all["rev"] = args["rev"].clone();
            let out = expenses::save(a, &all)?;
            plain("Expense changed.", out)
        }
        "edit_many" => {
            needed(model::ids(args, "ids"), "ids")?;
            let out = expenses::bulk(a, &json!({ "ids": args["ids"], "set": fields }))?;
            plain(format!("{} changed, {} left as they were.", out["changed"], out["skipped"]), out)
        }
        "split" => {
            let e = find("id")?;
            let out = expenses::split(a, args)?;
            let after = a.data()?;
            let parts: Vec<String> =
                model::ids(&out, "ids").iter().filter_map(|id| after.expense(*id)).map(|e| format!("{} {}", a.env.money_with(e.amount, &e.currency), after.category_name(e)).trim().to_string()).collect();
            let rows = vec![(a.env.t("card.now", &[]), line(e)), (a.env.t("card.rows", &[]), parts.join("\n"))];
            Done { title: "card.split", rows, seen: v.expense(e), ..plain("Expense split.", out) }
        }
        "merge" => {
            let (one, two) = (find("a")?, find("b")?);
            let out = expenses::pair(a, &json!({ "a": one.id, "b": two.id, "act": "merge", "take": args["take"] }))?;
            let after = a.data()?;
            let kept = out["id"].as_i64().and_then(|id| after.expense(id)).map(line).unwrap_or_default();
            let rows = vec![(a.env.t("card.now", &[]), format!("{}\n{}", line(one), line(two))), (a.env.t("card.keep", &[]), kept)];
            Done { title: "card.merge", rows, seen: json!([v.expense(one), v.expense(two)]), ..plain("Merged. The other one is in the trash.", out) }
        }
        "not_same" => plain("They no longer count as the same.", expenses::pair(a, &json!({ "a": args["a"], "b": args["b"], "act": "keep" }))?),
        "save_rule" => {
            let out = setup::rule_save(a, args)?;
            plain(format!("Rule kept. {} expenses filled.", out["filled"]), out)
        }
        "trash" | "restore" => {
            needed(model::ids(args, "ids"), "ids")?;
            let out = if action == "trash" { expenses::trash(a, args)? } else { expenses::restore(a, args)? };
            plain(format!("{} moved, {} left as they were.", out["n"], out["skipped"]), out)
        }
        _ => return Err(tell("unknown action")),
    })
}

fn edit_reports(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    Ok(match action {
        "create" => {
            let out = reports::create(a, args)?;
            plain(format!("Draft {} made. {} expenses were left out.", out["id"], out["skipped"]), out)
        }
        "edit" => {
            let mut all = args.clone();
            all["fields"] = args["extra"].clone();
            plain("Report changed.", reports::save(a, &all)?)
        }
        "put" | "take" => {
            needed(model::ids(args, "ids"), "ids")?;
            let out = if action == "put" { reports::put(a, args)? } else { reports::take(a, args)? };
            plain(format!("{} moved, {} left as they were.", out["n"], out["skipped"]), out)
        }
        "comment" => plain("Comment added.", reports::comment(a, args)?),
        _ => return Err(tell("unknown action")),
    })
}

fn decide_reports(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    let v = View::load(a)?;
    let d = &v.d;
    let ids = if action == "approve" { needed(model::ids(args, "ids"), "ids")? } else { args["id"].as_i64().into_iter().collect() };
    let mut picked = ids.iter().map(|id| d.report(*id).ok_or_else(|| tell(format!("No report {id}. Nothing was done.")))).collect::<Out<Vec<_>>>()?;
    if action == "approve" {
        picked.retain(|r| r.state == "review");
        if picked.is_empty() {
            return Err(tell("None of these reports is in review."));
        }
    }
    let part = model::ids(args, "ids");
    let inside: Vec<&Expense> = picked.iter().flat_map(|r| d.of_report(r.id)).filter(|e| action != "return_part" || part.contains(&e.id)).collect();
    let (title, out) = match action {
        "submit" => {
            let blocks = picked.first().map(|r| reports::blocks(a, &v, r)).transpose()?.unwrap_or_default();
            if !blocks.is_empty() {
                return Err(tell(format!("The rules stop this report: {}", json!(blocks))));
            }
            ("card.submit", reports::submit(a, args)?)
        }
        "recall" => ("card.recall", reports::recall(a, args)?),
        "approve" => ("card.approve", reports::approve(a, args)?),
        "return" => ("card.return", reports::give_back(a, &json!({ "id": args["id"], "reason": args["reason"] }))?),
        "return_part" => ("card.return_part", reports::give_back(a, args)?),
        _ => ("card.reopen", reports::reopen(a, args)?),
    };
    let t = |k: &str| a.env.t(k, &[]);
    let sums = limits::sums(&inside, &v.calcs);
    let broken = inside.iter().filter(|e| !v.calc(e.id).violations.is_empty()).count();
    let titles: Vec<String> = picked.iter().map(|r| r.title.clone()).collect();
    let mut rows = vec![(t("card.titles"), some_of(a, &titles))];
    if picked.len() > 1 {
        rows.insert(0, (t("card.count"), picked.len().to_string()));
    }
    if action == "return_part" {
        rows.push((t("card.expenses"), some_of(a, &inside.iter().map(|e| format!("{} {}", e.shop, a.env.money_with(e.amount, &e.currency))).collect::<Vec<_>>())));
    }
    rows.push((t("card.amount"), a.env.money_with(sums.total, &d.base)));
    if broken > 0 {
        rows.push((t("card.violations"), broken.to_string()));
    }
    if let Some(reason) = args["reason"].as_str().filter(|_| action.starts_with("return")) {
        rows.push((t("card.reason"), reason.trim().into()));
    }
    if let Some(on) = picked.first().and_then(|r| r.exported_on.clone()).filter(|_| action == "reopen") {
        rows.push((t("card.exported"), on));
    }
    let seen = json!([picked.iter().map(|r| json!([r.id, r.rev, r.state, r.title])).collect::<Vec<_>>(), inside.iter().map(|e| v.expense(e)).collect::<Vec<_>>()]);
    Ok(Done { title, rows, seen, ..plain("Done.", out) })
}

/// Everything `edit_policy` can touch, by name and field.
fn settings_map(a: &Act<'_>) -> Out<BTreeMap<(String, String), Value>> {
    let d = a.data()?;
    let t = |k: String| a.env.t(&k, &[]);
    let mut out = BTreeMap::new();
    let mut put = |item: String, field: &str, v: Value| {
        out.insert((item, field.to_string()), v);
    };
    for c in &d.categories {
        let name = d.full_name(c.id);
        for (k, v) in c.rules().as_object().into_iter().flatten() {
            put(name.clone(), k, if k == "limit" { c.limit.map_or(Value::Null, |n| json!(a.env.money(n, &d.base))) } else { v.clone() });
        }
        put(name.clone(), "code", json!(c.code));
        put(name, "on", json!(c.on));
    }
    for key in POLICIES {
        for (k, v) in d.policy[key].as_object().into_iter().flatten() {
            put(t(format!("policy_name.{key}")), k, if k == "amount" { v.as_i64().map_or(Value::Null, |n| json!(a.env.money(n, &d.base))) } else { v.clone() });
        }
    }
    for p in d.people.iter().filter(|p| !p.hidden) {
        put(p.name.clone(), "team", json!(p.team));
        put(p.name.clone(), "inside", json!(p.inside));
    }
    for c in &d.cards {
        let item = format!("{} {}", t("col.card".into()), c.last4);
        put(item.clone(), "name", json!(c.name));
        put(item.clone(), "kind", json!(t(format!("method.{}", c.kind))));
        put(item, "person", c.person.map_or(Value::Null, |p| json!(name_of(&d, p))));
    }
    for f in setup::fields(a.c)? {
        for k in ["kind", "required", "hint", "options", "initial"] {
            put(f["label"].as_str().unwrap_or_default().into(), k, f[k].clone());
        }
    }
    for f in setup::forms(a.c)? {
        let columns = f["columns"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|c| t(format!("col.{c}"))).collect::<Vec<_>>();
        put(f["name"].as_str().unwrap_or_default().into(), "columns", json!(columns));
    }
    for (k, v) in d.accounts.as_object().into_iter().flatten() {
        let item = if k == "vat" { t("col.vat".into()) } else { t(format!("method.{k}")) };
        put(item.clone(), "code", v["code"].clone());
        put(item, "account", v["name"].clone());
    }
    let own = t("card_field.settings".into());
    put(own.clone(), "base_currency", json!(d.base));
    put(own.clone(), "vat_rate", json!(d.vat_rate));
    put(own, "title_form", json!(d.title_form));
    Ok(out)
}

fn shown(a: &Act<'_>, field: &str, v: Option<&Value>) -> String {
    let t = |k: &str| a.env.t(k, &[]);
    match v {
        Some(Value::Bool(on)) => t(if *on { "sheet.yes" } else { "sheet.no" }),
        Some(Value::String(s)) if field == "limit_kind" => t(&format!("limit.{s}")),
        Some(Value::String(s)) if field == "receipt" => t(&format!("receipt_rule.{s}")),
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Array(all)) if !all.is_empty() => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        Some(Value::Number(n)) => n.to_string(),
        _ => t("card.empty"),
    }
}

/// What a new thing has before anyone sets it.
fn is_nothing(v: &Value) -> bool {
    matches!(v, Value::Null | Value::Bool(false)) || v == "" || v == "none" || v == "common" || v.as_array().is_some_and(Vec::is_empty)
}

fn edit_policy(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    let before = settings_map(a)?;
    let seen = {
        let d = a.data()?;
        let categories: Vec<Value> = d.categories.iter().map(|c| json!([c.id, c.rev, c.rules()])).collect();
        let people: Vec<Value> = d.people.iter().map(|p| json!([p.id, p.rev])).collect();
        json!([categories, people, d.policy, d.accounts, d.base, d.vat_rate, d.title_form, d.cards.iter().map(card_json).collect::<Vec<_>>(), setup::fields(a.c)?, setup::forms(a.c)?])
    };
    let mut fields = if args["fields"].is_object() { args["fields"].clone() } else { return Err(tell("`fields` must be an object")) };
    for k in ["id", "rev"] {
        if !args[k].is_null() {
            fields[k] = args[k].clone();
        }
    }
    if let Some(o) = fields.as_object_mut() {
        o.remove("force");
    }
    let out = match action {
        "category" => setup::category_save(a, &fields)?,
        "common" => setup::policy_save(a, &fields)?,
        "extra_field" => setup::field_save(a, &fields)?,
        "person" => setup::person_save(a, &fields)?,
        "card" => setup::wallet_save(a, &fields)?,
        "form" => setup::form_save(a, &fields)?,
        "settings" => setup::settings_save(a, &fields)?,
        _ => return Err(tell("unknown action")),
    };
    let after = settings_map(a)?;
    let mut rows = vec![];
    for key in before.keys().chain(after.keys().filter(|k| !before.contains_key(*k))) {
        let (was, is) = (before.get(key), after.get(key));
        if was == is || (was.is_none() && is.is_some_and(is_nothing)) || (is.is_none() && was.is_some_and(is_nothing)) {
            continue;
        }
        let label = format!("{}: {}", key.0, a.env.t(&format!("card_field.{}", key.1), &[]));
        rows.push((label, a.env.t("card.from_to", &[("now", shown(a, &key.1, was)), ("next", shown(a, &key.1, is))])));
    }
    if out.get("conflict").is_none() && rows.is_empty() {
        return Err(tell("This would change nothing."));
    }
    Ok(Done { title: "card.policy", seen, rows, ..plain("Changed.", out) })
}

fn delete(a: &Act<'_>, action: &str, args: &Value) -> Out<Done> {
    let v = View::load(a)?;
    let d = &v.d;
    let t = |k: &str| a.env.t(k, &[]);
    let gone = |what: &str| tell(format!("No such {what}. Nothing was deleted."));
    let named = |a: &Act<'_>, names: Vec<String>| vec![(t("card.count"), names.len().to_string()), (t("card.titles"), some_of(a, &names))];
    let in_list = |all: Vec<Value>, key: &str| all.into_iter().find(|f| f["id"] == args["id"]).map(|f| f[key].as_str().unwrap_or_default().to_string());
    let line = |shop: &str, n: i64, currency: &str| format!("{shop} {}", a.env.money_with(n, currency));
    Ok(match action {
        "expenses" => {
            let ids = needed(model::ids(args, "ids"), "ids")?;
            let all: Vec<&Expense> = ids.iter().filter_map(|id| d.expense(*id)).filter(|e| e.trashed_at.is_some()).collect();
            if all.is_empty() {
                return Err(tell("None of these is in the trash. Move them there first."));
            }
            let rows = vec![
                (t("card.count"), all.len().to_string()),
                (t("card.expenses"), some_of(a, &all.iter().map(|e| line(&e.shop, e.amount, &e.currency)).collect::<Vec<_>>())),
                (t("card.amount"), a.env.money_with(all.iter().map(|e| e.base).sum(), &d.base)),
            ];
            let seen = json!(all.iter().map(|e| json!([e.id, e.rev])).collect::<Vec<_>>());
            let out = expenses::purge(a, args)?;
            Done { title: "card.purge", rows, seen, ..plain(format!("{} deleted.", out["n"]), out) }
        }
        "reports" => {
            let ids = needed(model::ids(args, "ids"), "ids")?;
            let all: Vec<_> = ids.iter().filter_map(|id| d.report(*id)).filter(|r| r.state == "draft").collect();
            if all.is_empty() {
                return Err(tell("None of these is a draft."));
            }
            let sum: i64 = all.iter().flat_map(|r| d.of_report(r.id)).map(|e| e.base).sum();
            let mut rows = named(a, all.iter().map(|r| r.title.clone()).collect());
            rows.push((t("card.amount"), a.env.money_with(sum, &d.base)));
            let seen = json!(all.iter().map(|r| json!([r.id, r.rev, d.of_report(r.id).iter().map(|e| [e.id, e.rev]).collect::<Vec<_>>()])).collect::<Vec<_>>());
            let out = reports::delete(a, args)?;
            Done { title: "card.delete_reports", rows, seen, ..plain(format!("{} deleted.", out["n"]), out) }
        }
        "lines" => {
            let ids = needed(model::ids(args, "ids"), "ids")?;
            let all: Vec<_> = ids.iter().filter_map(|id| d.line(*id)).filter(|l| !d.expenses.iter().any(|e| e.card_line == Some(l.id))).collect();
            if all.is_empty() {
                return Err(tell("None of these can be deleted: they are expenses already or do not exist."));
            }
            let rows = vec![(t("card.count"), all.len().to_string()), (t("tab.lines"), some_of(a, &all.iter().map(|l| line(&l.shop, l.total, &l.currency)).collect::<Vec<_>>()))];
            let seen = json!(all.iter().map(|l| json!([l.id, l.rev, d.lines.iter().filter(|c| c.cancels == Some(l.id)).count()])).collect::<Vec<_>>());
            let out = lines::delete(a, args)?;
            Done { title: "card.delete_lines", rows, seen, ..plain(format!("{} deleted.", out["n"]), out) }
        }
        "category" => {
            let c = args["id"].as_i64().and_then(|id| d.category(id)).ok_or_else(|| gone("category"))?;
            let below: Vec<String> = d.categories.iter().filter(|x| x.parent == Some(c.id)).map(|x| x.name.clone()).collect();
            let used = d.expenses.iter().filter(|e| e.trashed_at.is_none() && e.category.is_some_and(|x| x == c.id || d.category(x).is_some_and(|x| x.parent == Some(c.id)))).count();
            let mut rows = vec![(t("col.category"), d.full_name(c.id)), (t("card.used"), used.to_string())];
            if !below.is_empty() {
                rows.push((t("card.children"), some_of(a, &below)));
            }
            let seen = json!([c.id, c.rev, used, below]);
            Done { title: "card.delete_category", rows, seen, ..plain("Category deleted.", setup::category_delete(a, args)?) }
        }
        "person" => {
            let p = args["id"].as_i64().and_then(|id| d.person(id)).ok_or_else(|| gone("person"))?;
            let used = d.expenses.iter().filter(|e| e.attendees.iter().any(|x| x.0 == p.id)).count();
            let rows = vec![(t("col.person"), p.name.clone()), (t("card.used"), used.to_string())];
            Done { title: "card.delete_person", rows, seen: json!([p.id, p.rev, used]), ..plain("Person taken off the list.", setup::person_delete(a, args)?) }
        }
        "sample" => {
            let (e, r, l) = (d.expenses.iter().filter(|e| e.sample), d.reports.iter().filter(|r| r.sample), d.lines.iter().filter(|l| l.sample && l.cancels.is_none()));
            let counts = [e.count(), r.count(), l.count()];
            if counts == [0, 0, 0] {
                return Err(tell("There is no sample."));
            }
            let rows = vec![(t("card.expenses"), counts[0].to_string()), (t("card.titles"), counts[1].to_string()), (t("tab.lines"), counts[2].to_string())];
            Done { title: "card.clear_sample", rows, seen: json!(counts), ..plain("Sample deleted.", sample::clear(a, args)?) }
        }
        "rule" => {
            let r = d.rules.iter().find(|r| args["id"] == r.id).ok_or_else(|| gone("rule"))?;
            let rows = vec![(t("col.shop"), r.shop.clone()), (t("col.category"), r.category.map(|c| d.full_name(c)).unwrap_or_default()), (t("col.memo"), r.memo.clone())];
            let seen = json!([r.id, r.shop, r.category, r.memo]);
            Done { title: "card.delete_rule", rows: rows.into_iter().filter(|r| !r.1.is_empty()).collect(), seen, ..plain("Rule deleted.", setup::rule_delete(a, args)?) }
        }
        "extra_field" => {
            let name = in_list(setup::fields(a.c)?, "label").ok_or_else(|| gone("field"))?;
            Done { title: "card.delete_field", rows: vec![(t("card_field.label"), name.clone())], seen: json!(name), ..plain("Field deleted.", setup::field_delete(a, args)?) }
        }
        "form" => {
            let name = in_list(setup::forms(a.c)?, "name").ok_or_else(|| gone("form"))?;
            Done { title: "card.delete_form", rows: vec![(t("card_field.name"), name.clone())], seen: json!(name), ..plain("Form deleted.", setup::form_delete(a, args)?) }
        }
        "card" => {
            let c = d.card(args["last4"].as_str().unwrap_or_default()).ok_or_else(|| gone("card"))?;
            let rows = vec![(t("col.card"), format!("{} {}", c.name, c.last4).trim().to_string())];
            Done { title: "card.delete_card", rows, seen: card_json(c), ..plain("Card taken off the list.", setup::wallet_delete(a, args)?) }
        }
        _ => return Err(tell("unknown action")),
    })
}

fn stamp(name: &str, args: &Value, seen: &Value) -> String {
    let mut h = DefaultHasher::new();
    json!([name, args, seen]).to_string().hash(&mut h);
    format!("{:x}", h.finish())
}

fn tool_and_action(name: &str, args: &Value) -> Out<(&'static Tool, &'static Action)> {
    let tool = EDITS.iter().find(|t| name.strip_prefix(PREFIX) == Some(t.name)).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let wanted = args["action"].as_str().unwrap_or_default();
    let action = tool.actions.iter().find(|a| a.name == wanted);
    let action = action.ok_or_else(|| tell(format!("`action` must be one of: {}", tool.actions.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
    match action.needs.iter().find(|k| args[**k].is_null()) {
        Some(k) => Err(tell(format!("`{}` needs `{k}`", action.name))),
        None => Ok((tool, action)),
    }
}

fn work(a: &Act<'_>, tool: &Tool, action: &str, args: &Value) -> Out<Done> {
    let done = match tool.name {
        "edit_expenses" => edit_expenses(a, action, args),
        "edit_reports" => edit_reports(a, action, args),
        "decide_reports" => decide_reports(a, action, args),
        "edit_policy" => edit_policy(a, action, args),
        _ => delete(a, action, args),
    };
    done.map_err(|e| in_english(a.env, e))
}

fn edit(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (tool, action) = tool_and_action(name, args)?;
    let asks = tool.asks.contains(&action.name);
    if asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", action.name)));
    }
    if asks && given.is_none() {
        return Err(tell("This needs the user's approval on a card in the app. Nothing was done."));
    }
    if action.name == "convert_lines" {
        let out = lines::convert(app, "ai", args)?;
        return done(format!("{} expenses made, {} lines left as they were.", model::ids(&out, "ids").len(), out["skipped"]), out);
    }
    let out = app.act("ai", |a| {
        let d = work(a, tool, action.name, args)?;
        if d.result.get("conflict").is_some() {
            return Ok(d.result);
        }
        if asks && given != Some(&json!(stamp(name, args, &d.seen))) {
            return Err(tell("What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."));
        }
        Ok(json!({ "summary": d.said, "result": d.result }))
    })?;
    match out.get("conflict") {
        Some(c) => done("Nothing was changed: it changed since you read it. These are the values of now; look at them and call again with their rev.", json!({ "changed": false, "gone": c["gone"], "now": c["now"] })),
        None => Ok(out),
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let env = app.env();
    let out = match name.strip_prefix(PREFIX).unwrap_or_default() {
        "find" => app.read(|a| find(a, args)),
        "get" => app.read(|a| get(a, args)),
        "status" => app.read(|a| status(a, args)),
        "add_expenses" => add_expenses(app, args),
        "review" => review::run(app, args).and_then(|v| {
            let by = if v["by"] == "model" { "" } else { " Checked by rules only." };
            done(format!("{} checked, {} fine, {} to look at.{by}", v["checked"], v["passed"], v["to_check"]), v)
        }),
        "export" => export(app, args, outside),
        "load_sample" => app.call_as("ai", "sample.load", &json!({})).and_then(|v| {
            let said = if v["added"] == true { "Sample added. It is made up." } else { "The sample is there already." };
            done(said, v)
        }),
        _ => edit(app, name, args, stamp, outside),
    };
    out.map_err(|e| in_english(&env, e))
}

/// What the person reads before allowing a call, in `lang`. The work is done to see what it does, and not kept.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let (tool, action) = tool_and_action(name, args)?;
    if !tool.asks.contains(&action.name) {
        return Err(tell(format!("`{}` needs no approval", action.name)));
    }
    app.try_out("ai", lang, |a| {
        let d = work(a, tool, action.name, args)?;
        if d.result.get("conflict").is_some() {
            return Err(tell("It changed since you read it. Read it again and use its new rev."));
        }
        let rows: Vec<Value> = d.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": a.env.t(d.title, &[]), "rows": rows, "stamp": stamp(name, args, &d.seen) }))
    })
}
