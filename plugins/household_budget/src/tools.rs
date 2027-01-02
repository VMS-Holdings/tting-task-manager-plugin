//! What an assistant can do here: the same data and actions as the screen, with the same checks. No tool asks a model.
//! What cannot be taken back shows a card first.
use crate::acts::{self, Say};
use crate::amount::{CURRENCIES, Money};
use crate::app::App;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::{answers, cats, offers};
use serde_json::{Map, Value, json};

const MONTH: &str = "household_budget_month";
pub const ENTRIES: &str = "household_budget_entries";
const BUDGETS: &str = "household_budget_budgets";
pub const OFFERS: &str = "household_budget_offers";
pub const LEARNED_ONES: &str = "household_budget_learned";
const MONTH_TOTAL: &str = "household_budget_month_total";
const PERIOD_TOTAL: &str = "household_budget_period_total";
pub const EDIT: &str = "household_budget_edit";
pub const BUDGET: &str = "household_budget_edit_budget";
pub const OFFER: &str = "household_budget_edit_offer";
pub const LEARNED: &str = "household_budget_edit_learned";
pub const SETTINGS: &str = "household_budget_settings";
pub const SAMPLE: &str = "household_budget_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = [MONTH_TOTAL, PERIOD_TOTAL];
pub const MOST: usize = 100;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &[], asks: false, covers }
}

const fn may(mut a: Act, may: &'static [&'static str]) -> Act {
    a.may = may;
    a
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 6] = [
    Edit { name: EDIT, does: "Changes the entries of the household budget: what was spent and what came in.", acts: &[
        may(act("add", "Adds 1 to 100 entries and gives their ids. An entry that is already there (same day, amount and memo) is left out and named in `already_there`. Paying a credit card bill is not an entry: what was bought with the card is.", &["entries"], &["entries.add"]), &["allow_duplicate"]),
        act("update", "Changes the given fields of one entry.", &["id", "set"], &["entries.update"]),
        asks(act("delete", "Removes 1 to 100 entries.", &["ids"], &["entries.delete"])),
    ] },
    Edit { name: BUDGET, does: "Changes the monthly budgets that household_budget_budgets gives.", acts: &[
        act("set", "Sets the budget of a month, the same for every month. Gives the amount before.", &["target", "amount"], &["budgets.save"]),
        // On the screen one save sets all of them, so `budgets.save` stands at `set` only and is not asked about there.
        asks(act("remove", "Removes one budget.", &["target"], &[])),
    ] },
    Edit { name: OFFER, does: "Settles what household_budget_offers gives: possible entries from the user's other plugins.", acts: &[
        may(act("take", "Makes an entry of one offer, when the user wants it. Give `amount` when the offer has none: ask the user for it. An offer with `may_be` is refused unless the user says it is another thing: then add `allow_duplicate`.", &["offer"], &["entries.add"]), &["amount", "date", "category", "method", "memo", "allow_duplicate"]),
        act("mark", "Says what becomes of offers without making an entry: `done` when the user does not want them or says `may_be` is the same thing, `apart` when it is not the same, `open` to offer them again.", &["offers", "mark"], &["offers.mark"]),
    ] },
    Edit { name: LEARNED, does: "Changes which category is remembered for a memo. Entries that are there stay as they are.", acts: &[
        act("set", "From now on a new entry with this memo gets this category. Gives the category before.", &["memo", "category"], &[]),
        may(act("forget", "Forgets the category of a memo.", &["memo"], &[]), &["kind"]),
    ] },
    Edit { name: SETTINGS, does: "The user's choices for the whole household budget.", acts: &[
        act("set_currency", "Sets the currency of every amount. Refused once there is an entry or a budget.", &["currency"], &["currency.set"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up entries and budgets to look around with.", acts: &[
        act("load", "Fills in two made-up months.", &[], &["sample.load"]),
        asks(act("clear", "Removes the made-up entries and budgets. The person's own stay.", &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 9] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("clock.set", "Puts another day in place of today, for the pictures of the plugin's page and the tests. No button does it."),
    ("read", "Has a model split a text into rows. The assistant reads the text itself and calls household_budget_edit."),
    ("read.stop", "Stops that reading."),
    ("draft.save", "Keeps what the person is writing in the box until they come back to it."),
    ("file.read", "Takes the text of a file the person dropped on the screen into the box, once."),
    ("entries.undo", "Takes back what the person has just saved on the screen. The assistant removes entries with household_budget_edit."),
    ("entries.restore", "Puts back what the person has just deleted on the screen, from a copy only the open screen holds."),
    ("look", "Has a model write the look at the month on the screen. The assistant says itself what stands out, from the `facts` of household_budget_month."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 6] = [
    ("settings", &[MONTH, OFFERS], &[SETTINGS], "It also holds what is the plugin's own: the language of the app, a counter of changes, the last answers of other plugins, and the text being written in the box."),
    ("entries", &[ENTRIES, MONTH, MONTH_TOTAL, PERIOD_TOTAL], &[EDIT, OFFER, SAMPLE], ""),
    ("budgets", &[BUDGETS, MONTH], &[BUDGET, SAMPLE], ""),
    ("learned", &[LEARNED_ONES], &[LEARNED], ""),
    ("looks", &[MONTH], &[], "Sentences a model wrote about a month when the person asked for them on the screen. They are no data of the person to correct."),
    ("offers", &[OFFERS], &[OFFER], ""),
];

pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn categories() -> Vec<&'static str> {
    cats::EXPENSE.iter().chain(&cats::INCOME).copied().collect()
}

fn fields() -> Value {
    json!({
        "kind": one_of(&["expense", "income"], "Default expense."),
        "date": text("YYYY-MM-DD."),
        "time": { "type": ["string", "null"], "description": "HH:MM, only when it is known." },
        "amount": { "type": "number", "description": "In the usual notation of the currency, such as 12000 won or 12.5 dollars. Money given back is an expense below zero." },
        "category": one_of(&categories(), "Of the same kind: household_budget_month lists the ids with their names."),
        "method": { "type": ["string", "null"], "enum": ["cash", "card", "bank", null], "description": "Only when it is known." },
        "memo": text("What it was for or where, in a few words. At most 60 characters."),
    })
}

/// The arguments of the tools that change something.
fn props() -> Value {
    let list = |of: Value, about: &str| json!({ "type": "array", "items": of, "minItems": 1, "maxItems": MOST, "description": about });
    let mut targets = vec!["total"];
    targets.extend(cats::EXPENSE);
    let mut all = fields();
    for (k, v) in [
        ("entries", list(schema(fields(), &["date", "amount"]), "Without a category, the one remembered for the same memo is taken, else `other`.")),
        ("allow_duplicate", json!({ "type": "boolean", "description": "Adds entries although the same ones are there." })),
        ("id", json!({ "type": "integer", "description": "Of one entry, from household_budget_entries." })),
        ("ids", list(json!({ "type": "integer" }), "Of entries, from household_budget_entries.")),
        ("set", schema(fields(), &[])),
        ("target", one_of(&targets, "`total` for the whole month, or an expense category.")),
        ("amount", json!({ "type": "number", "exclusiveMinimum": 0, "description": "In the usual notation of the currency. Of a budget: for a month." })),
        ("offer", text("The `id` of one offer, from household_budget_offers.")),
        ("offers", list(json!({ "type": "string" }), "The `id`s of offers, from household_budget_offers.")),
        ("mark", one_of(&offers::MARKS, "What becomes of them.")),
        ("currency", one_of(&CURRENCIES, "Three letters.")),
    ] {
        all[k] = v;
    }
    all
}

// ---------- what a call may hold ----------

fn is_type(v: &Value, kind: &str) -> bool {
    match kind {
        "string" => v.is_string(),
        "number" => v.is_number(),
        "integer" => v.is_i64(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => v.is_null(),
    }
}

fn in_words(kind: &str) -> &str {
    match kind {
        "string" => "a text",
        "number" => "a number",
        "integer" => "a whole number",
        "boolean" => "true or false",
        "array" => "a list",
        "object" => "an object",
        _ => "null",
    }
}

fn names<'a>(of: impl IntoIterator<Item = &'a str>) -> String {
    of.into_iter().collect::<Vec<_>>().join(", ")
}

/// Holds a value against the schema the tool shows. `at` is where it stands: `set.amount`, `ids[2]`.
fn fits(v: &Value, schema: &Value, at: &str) -> Out<()> {
    let kinds: Vec<&str> = schema["type"].as_str().into_iter().chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is_type(v, k)) {
        return Err(tell(format!("`{at}` must be {}", kinds.iter().map(|k| in_words(k)).collect::<Vec<_>>().join(" or "))));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        return Err(tell(format!("`{at}` must be one of: {}", names(of.iter().filter_map(Value::as_str)))));
    }
    if let Some(items) = v.as_array() {
        let most = schema["maxItems"].as_u64().unwrap_or(u64::MAX);
        if items.is_empty() || items.len() as u64 > most {
            return Err(tell(format!("`{at}` must hold 1 to {most}")));
        }
        for (n, x) in items.iter().enumerate() {
            fits(x, &schema["items"], &format!("{at}[{n}]"))?;
        }
    }
    if let Some(given) = v.as_object() {
        let props = &schema["properties"];
        let inside = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
        for (k, x) in given {
            let Some(of) = props.get(k) else {
                let takes = names(props.as_object().into_iter().flatten().map(|p| p.0.as_str()));
                return Err(tell(if takes.is_empty() { format!("This tool takes nothing, not `{}`", inside(k)) } else { format!("This tool does not take `{}`. It takes: {takes}", inside(k)) }));
            };
            fits(x, of, &inside(k))?;
        }
        if let Some(k) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !given.contains_key(*k)) {
            return Err(tell(format!("`{}` is needed", inside(k))));
        }
    }
    Ok(())
}

/// The arguments without the ones that are null, which is how some assistants leave one out.
fn given(args: &Value) -> Value {
    Value::Object(args.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect())
}

impl Edit {
    fn json(&self, outside: bool) -> Value {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = props();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>());
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        tool
    }

    /// The action a call names, once its arguments fit it.
    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", names(self.acts.iter().map(|a| a.name)))))?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "action" && !takes.contains(&k.as_str())) {
            return Err(tell(if takes.is_empty() { format!("`{name}` takes nothing else, not `{k}`") } else { format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", ")) }));
        }
        let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty);
        if let Some(k) = act.needs.iter().find(|k| empty(&args[**k])) {
            return Err(tell(format!("`{name}` needs `{k}`")));
        }
        fits(args, &self.json(false)["inputSchema"], "")?;
        Ok(act)
    }
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

/// The tools that only read: name, the methods they cover, what they tell, and their arguments.
fn looks() -> Vec<(&'static str, &'static [&'static str], &'static str, Value)> {
    let month = || schema(json!({ "month": text("YYYY-MM. Default: this month.") }), &[]);
    vec![
        (MONTH, &["state"], "One month of the household budget in numbers: income, spending, the comparison with the month before, the forecast for the end of the month, what may be spent a day, spending by category, the state of each budget, and `facts` that stand out. Also the currency, the category ids with their names, and whether made-up sample entries are mixed in (`sample`). `on_screen`, when there, is what the user already has on the screen about this month: `sentence` null is a standard sentence for that fact, and with `outdated` entries or budgets have changed since.", month()),
        (ENTRIES, &["state"], "Finds entries, the newest first, at most 100. `more` tells how many were left out. Money given back is an expense below zero.", schema(json!({
            "from": text("First day, YYYY-MM-DD. Default: the first day of this month."), "to": text("Last day, YYYY-MM-DD. Default: the last day of this month, or of the month of `from`."),
            "category": one_of(&categories(), "Only this category."), "kind": one_of(&["expense", "income"], "Only this kind."), "text": text("Words in the memo."),
        }), &[])),
        (BUDGETS, &["state", "last_month"], "The monthly budgets: the one for the whole month (`total`) and the one of each expense category, `budget` null where none is set, each with what was spent for it last month. A budget is the same for every month. How much of them is used this month is in household_budget_month.", schema(json!({}), &[])),
        (OFFERS, &["state", "offers.read"], "What the user's other plugins know of a month that is not in the budget yet. `offers`: subscription payments, money received for invoices and things bought, each a possible entry. `may_be` is an entry that may already be the same thing: ask the user. `planned_subscriptions`: payments of the month not written down yet, and `left_after` is what stays of the total budget once they are paid. Those in `unsure` look like an entry and are in no sum. `put_aside`: offers the user did not want. `read_on`: the plugin did not answer now, and this is from that day. Nothing here is an entry until the user agrees.", month()),
        (LEARNED_ONES, &[], "The category remembered for a memo: once the user has corrected the category of an entry, new entries with the same memo get it by themselves. By memo in small letters, at most 100; `more` tells how many were left out.", schema(json!({ "text": text("Words in the memo.") }), &[])),
        (MONTH_TOTAL, &[], "Only the sums of one month, always without the made-up sample: `income` and `expense`, whole numbers in the smallest unit of `currency` (1250 is 12.50 dollars, or 1250 won). Money given back lowers `expense`. For budgets, categories, the forecast or a comparison take household_budget_month.", month()),
        (PERIOD_TOTAL, &[], "Only the sums of the days from `from` to `to`, both counted, always without the made-up sample: `income` and `expense`, whole numbers in the smallest unit of `currency` (1250 is 12.50 dollars, or 1250 won), and `entries`, how many there are. With 0 entries nothing was written down for those days. For the entries themselves take household_budget_entries.",
            schema(json!({ "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD.") }), &["from", "to"])),
    ]
}

pub fn list(outside: bool) -> Vec<Value> {
    let look = |(name, covers, about, takes)| {
        let mut tool = json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": takes });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    };
    looks().into_iter().map(look).chain(EDITS.iter().map(|e| e.json(outside))).collect()
}

fn run(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let args = &given(args);
    let mut c = app.db()?;
    let money = app.money(&c)?;
    if let Some(look) = looks().into_iter().find(|l| l.0 == name) {
        fits(args, &look.3, "")?;
        return match name {
            MONTH => answers::month(app, &c, &money, args),
            ENTRIES => answers::entries(app, &c, &money, args),
            BUDGETS => answers::budgets(app, &c, &money),
            OFFERS => answers::offers(app, &c, &money, args),
            LEARNED_ONES => answers::learned(&c, args),
            MONTH_TOTAL => answers::month_total(app, &money, args),
            _ => answers::period_total(app, &money, args),
        };
    }
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if outside && act.asks {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let texts = app.env().texts;
    let tx = c.transaction()?;
    let plan = acts::plan(app, &tx, (edit.name, act.name), args, &Say { texts: &texts, money: &money })?;
    if act.asks && stamp != Some(&json!(plan.stamp)) {
        return Err(tell(if stamp.is_some() {
            "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// A locale key as words: the screen's own faults can reach a tool too.
fn plain(app: &App, f: Fault) -> Fault {
    match f.1.as_str() {
        "bad.month" => tell("`month` must be YYYY-MM"),
        "bad.date" => tell("`from` and `to` must both be days as YYYY-MM-DD"),
        key if key.strip_prefix("error.").is_some_and(|k| !k.contains(' ')) => Fault(f.0, app.env().texts.t("en", key, &[])),
        _ => f,
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| plain(app, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let (edit, args) = (edit_of(name)?, &given(args));
        let c = app.db()?;
        let texts = app.env().texts;
        let money = Money { lang: lang.into(), ..app.money(&c)? };
        let plan = acts::plan(app, &c, (edit.name, edit.act_of(args)?.name), args, &Say { texts: &texts, money: &money })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(|f| plain(app, f))
}
