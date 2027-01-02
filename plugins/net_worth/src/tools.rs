//! What an assistant can do here: the same data and actions as the screen, with the same checks. No tool asks a model.
use crate::acts::{self, Say};
use crate::answers;
use crate::app::App;
use crate::items::Kind;
use crate::money::CURRENCIES;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use serde_json::{Map, Value, json};

const SUMMARY: &str = "net_worth_summary";
pub const ITEMS: &str = "net_worth_items";
pub const RATES: &str = "net_worth_rates";
pub const HISTORY: &str = "net_worth_history";
const CHANGES: &str = "net_worth_changes";
pub const EDIT: &str = "net_worth_edit";
pub const EDIT_RECORD: &str = "net_worth_edit_record";
pub const EDIT_RATE: &str = "net_worth_edit_rate";
pub const SETTINGS: &str = "net_worth_settings";
pub const SAMPLE: &str = "net_worth_sample";
pub const MOST: usize = 100;

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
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
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 5] = [
    Edit { name: EDIT, does: "Changes the user's accounts, investments, other assets and loans. Look with net_worth_items first. Several items in one call are all changed or none.", acts: &[
        may(act("add", "Adds 1 to 100 items and gives their ids. An item with the same name, place, kind and currency as one that is there is left out and named in `already_there`: change that one with `update` or `trade`. Money spent and salary are not items.", &["items"], &["item.save", "preview.save"]), &["allow_duplicate"]),
        act("update", "Sets fields of 1 to 100 items to what they are now. A value that is given counts as checked today, also when it is the same. Gives each item before and after.", &["updates"], &["item.save", "preview.save", "bulk.save"]),
        may(act("trade", "Buys more of an investment (`buy`) or sells some or all of it (`sell`), adds to an account or a loan (`plus`) or takes away from it (`minus`, also for paying back a loan). An investment with `qty` needs `qty`, and `price` when buying. Everything else needs `amount`. Other items do not change: update the account the money came from or went to as well.", &["id", "side"], &["item.trade", "preview.save"]), &["qty", "price", "amount"]),
        act("close", "Marks one item as no longer there: sold, taken out or paid back in full. It leaves the sums and stays in past records.", &["id"], &["item.close"]),
        act("reopen", "Brings a closed item back with the values it had.", &["id"], &["item.reopen"]),
        asks(act("delete", "Removes 1 to 100 items from every record, as if they had never been written. Only for mistakes: use `close` for what was sold or paid back.", &["ids"], &["item.delete"])),
    ] },
    Edit { name: EDIT_RECORD, does: "Changes the records of past days that net_worth_history gives. A record is made by itself on each day something changes.", acts: &[
        asks(act("delete", "Removes the record of one day. The items stay as they are now. The newest record cannot be removed.", &["date"], &["record.delete"])),
    ] },
    Edit { name: EDIT_RATE, does: "Changes the exchange rates that net_worth_rates gives. They never change by themselves.", acts: &[
        act("set", "Sets how much one unit of a foreign currency is in the base currency. Gives the rate before.", &["currency", "rate"], &["rates.save"]),
        act("remove", "Removes the rate of a foreign currency. Items in that currency leave the sums.", &["currency"], &["rates.save"]),
    ] },
    Edit { name: SETTINGS, does: "The user's choices for the whole plugin. net_worth_summary tells what they are now.", acts: &[
        act("set_currency", "Sets the base currency and removes the exchange rates, which were in the one before. Refused once there is an item, closed ones too.", &["currency"], &["currency.set"]),
        act("hide_amounts", "Hides the amounts on the screen and the desktop, or shows them again. The tools give them either way.", &["on"], &["hide.set"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up items to look around with.", acts: &[
        act("load", "Fills in made-up items and four records. Refused when there is an item.", &[], &["sample.load"]),
        asks(act("clear", "Removes the made-up items and their records. What the user added stays.", &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 16] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("clock.set", "Puts another day in place of today, for the pictures of the plugin's page and the tests. No button does it."),
    ("read", "Has a model split a pasted text into rows. The assistant reads the text itself and calls net_worth_edit."),
    ("read.stop", "Stops that reading."),
    ("draft.save", "Keeps what the person is writing in the box until they come back to it."),
    ("file.read", "Takes the text of a file the person dropped on the screen into the box, once."),
    ("preview.calc", "Works out the sums while the person corrects rows they have not saved."),
    ("preview.move", "Puts a row that is not saved yet on another item."),
    ("undo", "Takes the last change back right after the click on the screen. The answers of the tools hold the values from before."),
    ("item.check", "Tells what is wrong with a box while the person types. The tools check the same when they save."),
    ("item.merge", "Brings a change from elsewhere into the panel a person has open."),
    ("bulk.check", "Tells what is wrong with the new values while the person types. The tools check the same when they save."),
    ("look", "Has a model write the explanation on the screen. The assistant explains the change itself, from net_worth_changes."),
    ("look.stop", "Stops that writing."),
    ("sample.text", "Puts a made-up text in the box, for the person to try what pasting does."),
    ("sample.keep", "Puts away the line on the screen that offers to remove the sample."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 7] = [
    ("settings", &[SUMMARY, CHANGES], &[SETTINGS], "It also holds what is the plugin's own: the language and model of the app, counters, and the text being written in the box."),
    ("items", &[ITEMS, SUMMARY], &[EDIT, SAMPLE], ""),
    ("rates", &[RATES, SUMMARY], &[EDIT_RATE, SETTINGS, SAMPLE], ""),
    ("records", &[HISTORY, CHANGES], &[EDIT, EDIT_RECORD, EDIT_RATE, SAMPLE], ""),
    ("record_items", &[HISTORY, CHANGES], &[EDIT, EDIT_RECORD, EDIT_RATE, SAMPLE], ""),
    ("looks", &[CHANGES], &[], "Explanations a model wrote for the screen when the person asked there. They are no data of the person to correct."),
    ("undo", &[], &[], "Holds the state before the last change for the undo button of the screen. The answers of the tools hold the values from before."),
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

fn number(about: &str) -> Value {
    json!({ "type": ["number", "null"], "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

pub fn fields() -> Value {
    json!({
        "kind": one_of(&Kind::ALL.map(Kind::id), "`cash`: accounts, deposits, savings, cash. `invest`: stocks, funds, crypto, gold, pension funds. `other`: a housing deposit, real estate, a car, money others owe. `loan`: anything to pay back. Cannot change later."),
        "name": text("At most 40 characters."),
        "place": text("The bank or broker. At most 30 characters."),
        "memo": text("At most 200 characters."),
        "currency": one_of(&CURRENCIES, "Default: the base currency. Cannot change later."),
        "amount": number("For cash, other and loan. What is left of a loan is above zero."),
        "qty": number("Of an investment: how many units, with at most 8 decimals. Needs `avg_price` or `price`. Null counts it by `cost` and `value` instead."),
        "avg_price": number("What one unit was bought for on average."),
        "price": number("What one unit is worth now. Leave it out when you do not know it: never make one up."),
        "cost": number("Of an investment without `qty`: what was paid for all of it."),
        "value": number("Of an investment without `qty`: what all of it is worth now."),
        "rate": number("Yearly interest in percent, 0 to 100, of cash or a loan."),
        "end_date": json!({ "type": ["string", "null"], "description": "YYYY-MM-DD, when it matures or ends. Not for `other`." }),
        "existing": json!({ "type": "boolean", "description": "Only for a new item: the user had it before and forgot to write it down, so it does not count as money saved since." }),
    })
}

fn props() -> Value {
    let list = |of: Value, about: &str| json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": of, "description": about });
    let id = json!({ "type": "integer", "description": format!("Of one item, from {ITEMS}.") });
    let mut set = fields();
    if let Some(m) = set.as_object_mut() {
        ["kind", "currency", "existing"].iter().for_each(|k| drop(m.remove(*k)));
    }
    json!({
        "items": list(schema(fields(), &["kind", "name"]), "Amounts are in the usual notation of the item's currency."),
        "allow_duplicate": { "type": "boolean", "description": "Adds items although the same ones are there." },
        "updates": list(schema(json!({ "id": id, "set": schema(set, &[]) }), &["id", "set"]), "Only the fields that change. Null empties a field that may be empty."),
        "id": id, "ids": list(json!({ "type": "integer" }), &format!("Of items, from {ITEMS}.")),
        "side": one_of(&["buy", "sell", "plus", "minus"], "`buy` and `sell` for investments, `plus` and `minus` for the rest."),
        "qty": { "type": "number", "exclusiveMinimum": 0, "description": "How many units were bought or sold." },
        "price": { "type": "number", "minimum": 0, "description": "What one unit was bought for." },
        "amount": { "type": "number", "exclusiveMinimum": 0, "description": "In the currency of the item." },
        "date": text(&format!("Of one record, YYYY-MM-DD, from {HISTORY}.")),
        "currency": one_of(&CURRENCIES, "Three letters."),
        "rate": { "type": "number", "exclusiveMinimum": 0, "description": "In the base currency for ONE unit." },
        "on": { "type": "boolean", "description": "true hides them, false shows them." },
    })
}

impl Edit {
    /// `None` when nothing is left that needs no card.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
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
        Some(tool)
    }

    /// The action a call names, once its arguments fit it.
    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "action" && !takes.contains(&k.as_str())) {
            return Err(tell(if takes.is_empty() { format!("`{name}` takes nothing else, not `{k}`") } else { format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", ")) }));
        }
        let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty);
        match act.needs.iter().find(|k| empty(&args[**k])) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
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

pub fn list(outside: bool) -> Vec<Value> {
    let look = |name: &str, covers: &[&str], about: &str, props: Value| {
        let mut tool = json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": schema(props, &[]) });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    };
    let looks = [
        look(SUMMARY, &["state"], "The user's net worth in numbers: assets, loans, sums by kind and by place, investment gain, monthly interest of loans, items left out of the sums and why, old values, what ends within 30 days, exchange rates with the day they were written, the base currency, whether the user hides the amounts on the screen (`amounts_hidden`), and whether made-up sample items are mixed in (`sample`). Prices and rates do not update by themselves.", json!({})),
        look(ITEMS, &["state"], "Finds items (accounts, investments, other assets, loans) with every field, their gain and the day their value was checked. The largest first, at most 100; `more` tells how many come after them.", json!({
            "kind": one_of(&Kind::ALL.map(Kind::id), "Only this kind."), "place": text("Words in the bank or broker."), "text": text("Words in the name."),
            "status": one_of(&["open", "closed", "all"], "Default open. Closed items were sold, taken out or paid back."),
            "skip": { "type": "integer", "minimum": 0, "description": "How many of them you have already." },
        })),
        look(RATES, &["state"], "The exchange rates the user wrote down: what one unit of each foreign currency is in the base currency, the day it was written and how many items use it. `rate` null: items are in that currency and it has no rate, so they are in no sum.", json!({})),
        look(HISTORY, &["state"], "Net worth, assets, loans and investment gain of each recorded day, the newest first, at most 100; `more` tells how many are older. With `date`, one record: the items as they were on that day, and its exchange rates.", json!({
            "before": text("Only records before this day, YYYY-MM-DD."), "date": text("One recorded day, YYYY-MM-DD."),
        })),
        look(CHANGES, &["state", "budget.read"], "Why the net worth of two recorded days differs, in five parts that add up exactly: `money` put in or taken out, `price` of investments, `fx`, `revalue` of other assets, `filled` in later. Also the items of each part and the facts that stand out. `household_budget`, when there, is the income and spending the user wrote in the Household budget plugin for the same days, from the day after `from`, and what was `left`. It is not one of the parts and the balances already hold it: never add it to anything. When `left` is not the same as the difference, say only what is written there and do not guess why. `read_on` is the day it was read, when that plugin did not answer now. `on_screen`, when there, is the explanation the user already has on the screen for these days; `outdated` when the numbers have changed since.", json!({
            "from": text("The earlier day, YYYY-MM-DD, one of net_worth_history. Default: the last record 25 days or more before `to`, else the first."), "to": text("The later day. Default: the newest record."),
        })),
    ];
    looks.into_iter().chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (mut c, ctx) = (app.db()?, app.ctx());
    match name {
        SUMMARY => return answers::summary(&ctx, &c),
        ITEMS => return answers::items(&ctx, &c, args),
        RATES => return answers::rates(&ctx, &c),
        HISTORY => return answers::history(&ctx, &c, args),
        CHANGES => return answers::changes(app, &ctx, &c, args),
        _ => {}
    }
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if outside && act.asks {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let tx = c.transaction()?;
    let plan = acts::plan(&ctx, &tx, (edit.name, act.name), args, &Say { texts: &ctx.texts, lang: &ctx.lang })?;
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some() {
            "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// The faults of the screen are locale keys. An assistant gets the reason and the way on.
fn plain(f: Fault) -> Fault {
    let said = match f.1.as_str() {
        "error.gone" => "There is no such open item or record. Take ids and dates from the other net_worth tools.",
        "error.not_empty" => "Sample items can be loaded only when there is no item, closed ones included. Nothing was added.",
        "error.currency_fixed" => "The base currency cannot change once there is an item. Closed and sample items count too.",
        "error.last_record" => "The newest record is what the items are now and cannot be removed.",
        "error.order" => "`from` must be an earlier day than `to`",
        "error.storage" => "The data file could not be written. Nothing was changed.",
        s if s.starts_with("error.") && !s.contains(' ') => "It did not work. Nothing was changed.",
        _ => return f,
    };
    Fault(f.0, said.into())
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(plain)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let edit = edit_of(name)?;
        let (c, ctx) = (app.db()?, app.ctx());
        let plan = acts::plan(&ctx, &c, (edit.name, edit.act_of(args)?.name), args, &Say { texts: &ctx.texts, lang })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(plain)
}
