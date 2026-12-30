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
const HISTORY: &str = "net_worth_history";
const CHANGES: &str = "net_worth_changes";
const EDIT: &str = "net_worth_edit";
pub const MOST: usize = 100;

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

const ACTS: [Act; 11] = [
    act("add", "Adds 1 to 100 items and gives their ids. An item with the same name, place, kind and currency as one that is there is left out and named in `already_there`: change that one with `update` or `trade`. Money spent and salary are not items.", &["items"], &["allow_duplicate"]),
    act("update", "Sets fields of 1 to 100 items to what they are now. A value that is given counts as checked today, also when it is the same. Gives each item before and after.", &["updates"], &[]),
    act("trade", "Buys more of an investment (`buy`) or sells some or all of it (`sell`), adds to an account or a loan (`plus`) or takes away from it (`minus`, also for paying back a loan). An investment with `qty` needs `qty`, and `price` when buying. Everything else needs `amount`. Other items do not change: update the account the money came from or went to as well.", &["id", "side"], &["qty", "price", "amount"]),
    act("close", "Marks one item as no longer there: sold, taken out or paid back in full. It leaves the sums and stays in past records.", &["id"], &[]),
    act("reopen", "Brings a closed item back with the values it had.", &["id"], &[]),
    asks(act("delete", "Removes 1 to 100 items from every record, as if they had never been written. Only for mistakes: use `close` for what was sold or paid back.", &["ids"], &[])),
    asks(act("delete_record", "Removes the record of one day. The newest record cannot be removed.", &["date"], &[])),
    act("set_rate", "Sets how much one unit of a foreign currency is in the base currency. `rate` null removes it, and items in that currency leave the sums.", &["currency"], &["rate"]),
    act("set_currency", "Sets the base currency. Refused once there is an item, closed ones too.", &["currency"], &[]),
    act("load_sample", "Fills in made-up items and four records to look around. Refused when there is an item.", &[], &[]),
    asks(act("clear_sample", "Removes the made-up items and their records. What the user added stays.", &[], &[])),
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

fn edit(outside: bool) -> Value {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let lines: Vec<String> = acts
        .iter()
        .map(|a| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        })
        .collect();
    let list = |of: Value, about: &str| json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": of, "description": about });
    let id = json!({ "type": "integer", "description": format!("Of one item, from {ITEMS}.") });
    let mut set = fields();
    if let Some(m) = set.as_object_mut() {
        ["kind", "currency", "existing"].iter().for_each(|k| drop(m.remove(*k)));
    }
    let all = json!({
        "items": list(schema(fields(), &["kind", "name"]), "Amounts are in the usual notation of the item's currency."),
        "allow_duplicate": { "type": "boolean", "description": "Adds items although the same ones are there." },
        "updates": list(schema(json!({ "id": id, "set": schema(set, &[]) }), &["id", "set"]), "Only the fields that change. Null empties a field that may be empty."),
        "id": id, "ids": list(json!({ "type": "integer" }), &format!("Of items, from {ITEMS}.")),
        "side": one_of(&["buy", "sell", "plus", "minus"], "`buy` and `sell` for investments, `plus` and `minus` for the rest."),
        "qty": { "type": "number", "exclusiveMinimum": 0, "description": "How many units were bought or sold." },
        "price": { "type": "number", "minimum": 0, "description": "What one unit was bought for." },
        "amount": { "type": "number", "exclusiveMinimum": 0, "description": "In the currency of the item." },
        "date": text(&format!("Of one record, YYYY-MM-DD, from {HISTORY}.")),
        "currency": one_of(&CURRENCIES, "For `set_rate` the foreign one."),
        "rate": number("In the base currency for ONE unit, above 0."),
    });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT, "description": format!("Changes the user's assets and loans. Look with {ITEMS} first. Several items in one call are all changed or none.\n{}", lines.join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    edit
}

pub fn list(outside: bool) -> Vec<Value> {
    let look = |name: &str, about: &str, props: Value| json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": schema(props, &[]) });
    vec![
        look(SUMMARY, "The user's net worth in numbers: assets, loans, sums by kind and by place, investment gain, monthly interest of loans, items left out of the sums and why, old values, what ends within 30 days, exchange rates with the day they were written, the base currency, and whether made-up sample items are mixed in (`sample`). Prices and rates do not update by themselves.", json!({})),
        look(ITEMS, "Finds items (accounts, investments, other assets, loans) with every field, their gain and the day their value was checked. The largest first, at most 100; `more` tells how many were left out.", json!({
            "kind": one_of(&Kind::ALL.map(Kind::id), "Only this kind."), "place": text("Words in the bank or broker."), "text": text("Words in the name."),
            "status": one_of(&["open", "closed", "all"], "Default open. Closed items were sold, taken out or paid back."),
        })),
        look(HISTORY, "Net worth, assets, loans and investment gain of each recorded day, the newest first, at most 100.", json!({})),
        look(CHANGES, "Why the net worth of two recorded days differs, in five parts that add up exactly: `money` put in or taken out, `price` of investments, `fx`, `revalue` of other assets, `filled` in later. Also the items of each part and the facts that stand out. `household_budget`, when there, is the income and spending the user wrote in the Household budget plugin for the same days, from the day after `from`, and what was `left`. It is not one of the parts and the balances already hold it: never add it to anything. When `left` is not the same as the difference, say only what is written there and do not guess why. `read_on` is the day it was read, when that plugin did not answer now.", json!({
            "from": text("The earlier day, YYYY-MM-DD, one of net_worth_history. Default: the last record 25 days or more before `to`, else the first."), "to": text("The later day. Default: the newest record."),
        })),
        edit(outside),
    ]
}

/// The action a call names, once its arguments fit it.
fn act_of(args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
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

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (mut c, ctx) = (app.db()?, app.ctx());
    match name {
        SUMMARY => return answers::summary(&ctx, &c),
        ITEMS => return answers::items(&ctx, &c, args),
        HISTORY => return answers::history(&ctx, &c),
        CHANGES => return answers::changes(app, &ctx, &c, args),
        EDIT => {}
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }
    let act = act_of(args)?;
    if outside && act.asks {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let tx = c.transaction()?;
    let plan = acts::plan(&ctx, &tx, act, args, &Say { texts: &ctx.texts, lang: &ctx.lang })?;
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
        if name != EDIT {
            return Err(tell(format!("unknown tool: {name}")));
        }
        let (c, ctx) = (app.db()?, app.ctx());
        let plan = acts::plan(&ctx, &c, act_of(args)?, args, &Say { texts: &ctx.texts, lang })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(plain)
}
