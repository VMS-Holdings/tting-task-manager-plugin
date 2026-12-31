//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::acts::{self, Done};
use crate::app::{App, Cx};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::{clock, db};
use serde_json::{Map, Value, json};

/// One action of a tool.
pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    takes: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], takes: &'static [&'static str]) -> Act {
    Act { name, does, needs, takes, asks: false }
}

const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str], takes: &'static [&'static str]) -> Act {
    Act { name, does, needs, takes, asks: true }
}

pub struct Tool {
    pub name: &'static str,
    about: &'static str,
    /// Empty: the tool does one thing.
    pub acts: &'static [Act],
    takes: &'static [&'static str],
    reads: bool,
}

const RECORD: &[&str] = &["partner", "at", "memo", "draft"];
const FILTER: &[&str] = &["from", "to", "items", "kinds", "partners", "tags", "memo_has", "changed", "sort"];
const FIELDS: &[&str] = &["name", "sku", "barcode", "buy", "sell", "safety", "attributes", "same_barcode_ok"];
const PARTNER: &[&str] = &["phone", "email", "address", "memo", "same_name_ok"];

pub const OWN_ITEMS: &str = "inventory_own_items";
pub const ON_DAY: &str = "inventory_on_day";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = [OWN_ITEMS, ON_DAY];

const TOOLS: [Tool; 13] = [
    Tool {
        name: "inventory_find",
        about: "Finds items with their stock, safety stock and status (low, soon, over, ok). Every word of `text` must be in the name, SKU, barcode, an attribute or a price. One item alone comes with its latest records and what was changed about it. Use it first to turn a name into an id.",
        acts: &[],
        takes: &["text", "in_stock", "status", "limit"],
        reads: true,
    },
    Tool { name: "inventory_low", about: "What is running out: `low` is at or under the safety stock, `soon` up to 1.2 times it, `over` more than 3 times it. `gap` is the stock less the safety stock. Items without a safety stock are not here.", acts: &[], takes: &[], reads: true },
    Tool {
        name: "inventory_history",
        about: "Records of stock in, stock out and adjustments, the newest first. With `id`, one record with its lines and versions; `version` shows an old one. Deleted records come only with `changed`: [\"deleted\"].",
        acts: &[],
        takes: &["id", "version", "from", "to", "items", "kinds", "partners", "tags", "memo_has", "changed", "sort", "limit"],
        reads: true,
    },
    Tool { name: "inventory_summary", about: "For a period, how many of each item came in, went out and were corrected, and the stock at its end. Without days, all time.", acts: &[], takes: &["from", "to", "daily"], reads: true },
    Tool { name: OWN_ITEMS, about: "The person's own items with their current stock, by name, without the sample: what another plugin picks an item from. Every word of `text` must be in the name, SKU or barcode. At most 50, 20 without `limit`. `total` is how many fit. `detail` tells items of one name apart.", acts: &[], takes: &["text", "limit"], reads: true },
    Tool { name: ON_DAY, about: "All of the person's own items at the end of one day with what they cost to buy, without the sample. `price` is null when none is written, and `amount` is the stock by the price. `currency` is null, since prices are written without one. `unknown`: how many more items have a stock that cannot be told for that day.", acts: &[], takes: &["day"], reads: true },
    Tool {
        name: "inventory_record",
        about: "Records a change of stock. The answer has the stock before and after for each item and the items that are low now.",
        acts: &[
            act("in", "Goods came in. `quantity` is how many.", &["lines"], RECORD),
            act("out", "Goods went out. Refused when it is more than there is.", &["lines"], RECORD),
            act("adjust", "The stock was counted. `quantity` is the new stock, not the difference.", &["lines"], RECORD),
            asking("out_over", "Goods went out, more than there is: the stock falls below 0.", &["lines"], &["partner", "at", "memo"]),
        ],
        takes: &[],
        reads: false,
    },
    Tool {
        name: "inventory_drafts",
        about: "Records that are saved for later. They do not change the stock until they are finished.",
        acts: &[
            act("list", "Shows them.", &[], &["kind"]),
            act("save", "Makes one, or changes the one with `id`. A quantity may be null.", &[], &["id", "kind", "lines", "partner", "at", "memo"]),
            act("finish", "Turns them into records, all or none.", &["ids"], &[]),
            asking("finish_over", "The same when more goes out than there is.", &["ids"], &[]),
            asking("delete", "Deletes them for good.", &["ids"], &[]),
        ],
        takes: &[],
        reads: false,
    },
    Tool {
        name: "inventory_fix",
        about: "Changes a record of the past. Every stock after it is worked out again.",
        acts: &[
            asking("edit", "Changes what is given and leaves the rest. `lines` replaces all lines.", &["id"], &["lines", "partner", "at", "memo"]),
            asking("delete", "Takes the record out of the stock. This cannot be undone.", &["id"], &["reason"]),
            asking("revert", "Goes back to what the record said in an older `version`.", &["id", "version"], &[]),
        ],
        takes: &[],
        reads: false,
    },
    Tool {
        name: "inventory_items",
        about: "Adds, changes and removes items. The stock is changed only by inventory_record.",
        acts: &[
            act("add", "Adds 1 to 100 items, all or none. `initial` is the stock they start with.", &["new_items"], &["same_barcode_ok"]),
            act("add_options", "Adds an item for every combination of the values in `options`, 100 at most.", &["name", "options"], &["buy", "sell", "safety", "initial", "attributes"]),
            act("edit", "Changes the given fields of one item.", &["item"], FIELDS),
            asking("edit_many", "Sets the same value on several items.", &["items", "set"], &[]),
            asking("delete", "Deletes items. Their records stay and they can be restored.", &["items"], &[]),
            act("restore", "Brings deleted items back, by their ids.", &["ids"], &[]),
            act("deleted", "Shows the deleted items.", &[], &[]),
        ],
        takes: &[],
        reads: false,
    },
    Tool {
        name: "inventory_safety",
        about: "The safety stock of items and the notice when stock falls to it.",
        acts: &[
            act("set", "Sets it for each item. null means not set, which is not the same as 0.", &["rows"], &[]),
            act("suggest", "Works out a week of what went out on average. Nothing is saved.", &[], &["items"]),
            act("alarm", "Turns the daily notice on or off and sets its times.", &["on"], &["times"]),
        ],
        takes: &[],
        reads: false,
    },
    Tool {
        name: "inventory_setup",
        about: "Attributes of items (category, brand, size), partners (suppliers and customers) and the sample data.",
        acts: &[
            act("list", "Shows attributes and partners with their ids.", &[], &[]),
            act("attr_add", "Adds an attribute.", &["name", "attr_kind"], &[]),
            act("attr_rename", "Renames one.", &["id", "name"], &[]),
            act("attr_order", "Puts them in this order.", &["ids"], &[]),
            asking("attr_delete", "Deletes one with its values in all items. This cannot be undone.", &["id"], &[]),
            act("partner_add", "Adds a partner.", &["name", "partner_kind"], PARTNER),
            act("partner_edit", "Changes the given fields of one.", &["id"], &["name", "phone", "email", "address", "memo", "same_name_ok"]),
            asking("partner_delete", "Deletes partners. Old records still name them.", &["ids"], &[]),
            act("partner_restore", "Brings deleted partners back.", &["ids"], &[]),
            act("load_sample", "Adds made-up items and records to look around.", &[], &[]),
            asking("clear_sample", "Removes the made-up data. What the person changed or wrote stays.", &[], &[]),
        ],
        takes: &[],
        reads: false,
    },
    Tool {
        name: "inventory_export",
        about: "Makes an Excel file. In the app it goes to the Downloads folder.",
        acts: &[
            act("items", "The items with their stock.", &[], &["items"]),
            act("history", "The records, narrowed the same way as in inventory_history.", &[], FILTER),
            act("low", "What is low, soon low or too much.", &[], &[]),
            act("summary", "Totals by item, or by day with `daily`.", &[], &["from", "to", "daily"]),
            act("partners", "Suppliers and customers.", &[], &[]),
            act("tx", "One record.", &["id"], &[]),
            act("tx_pdf", "Only the screen can make a PDF. This says where.", &["id"], &[]),
        ],
        takes: &[],
        reads: false,
    },
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn prop(name: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let whole = |about: &str| json!({ "type": "integer", "description": about });
    let yes = |about: &str| json!({ "type": "boolean", "description": about });
    let number = |about: &str| json!({ "type": "number", "minimum": 0, "description": about });
    let item = json!({ "type": ["integer", "string"], "description": "The id or the SKU of an item." });
    let list = |of: Value, most: usize, about: &str| json!({ "type": "array", "items": of, "minItems": 1, "maxItems": most, "description": about });
    let one_of = |of: &[&str]| json!({ "type": "string", "enum": of });
    let attributes = json!({ "type": "object", "description": "Values by the name of the attribute, such as {\"Brand\": \"X\"}. An empty text clears one.", "additionalProperties": { "type": ["string", "number"] } });
    match name {
        "text" => text("Words to look for."),
        "in_stock" => yes("Only items with a stock above 0."),
        "status" => one_of(&["low", "soon", "over", "ok"]),
        "limit" => json!({ "type": "integer", "minimum": 1, "maximum": 200 }),
        "id" => whole("The id."),
        "ids" => list(json!({ "type": "integer" }), 100, "The ids."),
        "version" => whole("A version of the record."),
        "day" => text("YYYY-MM-DD."),
        "from" => text("The first day, YYYY-MM-DD."),
        "to" => text("The last day, YYYY-MM-DD."),
        "item" => item,
        "items" => list(item, 100, "Items by id or SKU."),
        "kind" => one_of(&["in", "out", "adjust"]),
        "kinds" => list(one_of(&["in", "out", "adjust"]), 3, "Only these kinds."),
        "partner" => json!({ "type": ["integer", "string", "null"], "description": "The id or the exact name of a supplier (stock in) or a customer (stock out)." }),
        "partners" => list(json!({ "type": "integer" }), 100, "Partner ids."),
        "tags" => list(json!({ "type": "string" }), 20, "Only records with one of these #tags in the note."),
        "memo_has" => text("Only records whose note has this text."),
        "changed" => list(one_of(&["edited", "deleted"]), 2, "Only edited records, only deleted ones, or either."),
        "sort" => one_of(&["at", "updated"]),
        "daily" => yes("By day as well."),
        "lines" => {
            let props = json!({ "item": item, "quantity": { "type": ["number", "null"], "description": "Up to 4 decimals." } });
            list(schema(props, &["item", "quantity"]), 200, "One line for each item.")
        }
        "at" => text("When it happened, YYYY-MM-DD or YYYY-MM-DD HH:MM. Without it, now. Never in the future."),
        "memo" => text("A note. #words in it are tags."),
        "draft" => yes("Save it as a draft instead. The stock does not change."),
        "reason" => text("Why, at most 200 letters."),
        "name" => text("The name."),
        "sku" => text("A code no other item has. Empty makes one."),
        "barcode" => text("The barcode."),
        "buy" => number("What the company pays, up to 3 decimals."),
        "sell" => number("What customers pay, up to 3 decimals."),
        "safety" => json!({ "type": ["number", "null"], "minimum": 0, "description": "The safety stock. null: not set." }),
        "initial" => number("The stock it starts with."),
        "attributes" => attributes,
        "same_barcode_ok" => yes("The user wants it although another item has this barcode."),
        "same_name_ok" => yes("The user wants it although a partner has this name."),
        "new_items" => {
            let props: Map<String, Value> = ["name", "sku", "barcode", "buy", "sell", "safety", "initial", "attributes"].iter().map(|p| (p.to_string(), prop(p))).collect();
            list(schema(Value::Object(props), &["name"]), 100, "The items to add.")
        }
        "options" => list(schema(json!({ "attribute": { "type": "string" }, "values": { "type": "array", "items": { "type": "string" } } }), &["attribute", "values"]), 10, "Values for each text attribute."),
        "set" => {
            let props: Map<String, Value> = ["name", "buy", "sell", "safety", "attributes"].iter().map(|p| (p.to_string(), prop(p))).collect();
            schema(Value::Object(props), &[])
        }
        "rows" => list(schema(json!({ "item": item, "safety": { "type": ["number", "null"], "minimum": 0 } }), &["item", "safety"]), 100, "One row for each item."),
        "on" => yes("Whether the notice comes."),
        "times" => list(json!({ "type": "string" }), 5, "Times of the day, HH:MM."),
        "attr_kind" => one_of(&crate::attrs::KINDS),
        "partner_kind" => one_of(&["supplier", "customer"]),
        _ => text(""),
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    TOOLS.iter().map(|t| describe(t, outside)).collect()
}

fn describe(t: &Tool, outside: bool) -> Value {
    let acts: Vec<&Act> = t.acts.iter().filter(|a| !outside || !a.asks).collect();
    let quoted = |names: &[&str]| format!("`{}`", names.join("`, `"));
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", quoted(a.needs)) };
        let takes = if a.takes.is_empty() { String::new() } else { format!(" Takes {}.", quoted(a.takes)) };
        format!("- `{}`: {}{needs}{takes}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let mut props = Map::new();
    let mut about = t.about.to_string();
    if t.acts.iter().any(|a| a.asks) && outside {
        about += " Actions that need the user's approval work only inside the app.";
    }
    if !acts.is_empty() {
        about = format!("{about}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n"));
        props.insert("action".into(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }));
    } else if !t.acts.is_empty() {
        props.insert("action".into(), json!({ "type": "string" }));
    }
    for p in acts.iter().flat_map(|a| a.needs.iter().chain(a.takes)).chain(t.takes) {
        props.entry(p.to_string()).or_insert_with(|| prop(p));
    }
    let need: &[&str] = match t.name {
        OWN_ITEMS => {
            props["limit"]["maximum"] = json!(crate::share::MOST);
            &[]
        }
        ON_DAY => &["day"],
        _ if t.acts.is_empty() => &[],
        _ => &["action"],
    };
    let ask: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut out = json!({ "name": t.name, "description": about, "inputSchema": schema(Value::Object(props), need), "annotations": { "readOnlyHint": t.reads, "destructiveHint": !ask.is_empty() } });
    if !ask.is_empty() {
        out["ask"] = json!(ask);
    }
    out
}

fn chosen(name: &str, args: &Value) -> Out<(&'static Tool, Option<&'static Act>)> {
    let t = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    if t.acts.is_empty() {
        let stray = args.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !t.takes.contains(&k.as_str()));
        if let Some(k) = stray.filter(|_| GIVES.contains(&name)) {
            return Err(tell(format!("`{name}` takes `{}`, not `{k}`", t.takes.join("`, `"))));
        }
        return Ok((t, None));
    }
    let action = args["action"].as_str().unwrap_or_default();
    let all = || t.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", ");
    let a = t.acts.iter().find(|a| a.name == action).ok_or_else(|| tell(format!("`action` must be one of: {}", all())))?;
    if let Some(missing) = a.needs.iter().find(|n| args.get(**n).is_none_or(Value::is_null)) {
        return Err(tell(format!("`{action}` needs `{missing}`")));
    }
    Ok((t, Some(a)))
}

/// Milliseconds mean little to a model: times are written out.
fn readable(v: &mut Value) {
    match v {
        Value::Array(list) => list.iter_mut().for_each(readable),
        Value::Object(map) => {
            map.remove("photo");
            for (k, v) in map.iter_mut() {
                match v.as_i64() {
                    Some(ms) if ["at", "created_at", "updated_at", "deleted_at"].contains(&k.as_str()) => *v = json!(clock::stamp(ms)),
                    _ => readable(v),
                }
            }
        }
        _ => {}
    }
}

fn finish(app: &App, done: Done, outside: bool) -> Rpc {
    let mut out = json!({ "summary": done.said, "result": done.result });
    if let Some(made) = done.file {
        if outside {
            app.read(|cx| {
                out["result"]["path"] = crate::export::place(cx, &made);
                Ok(Value::Null)
            })?;
            out["summary"] = json!(format!("{} It is at {}.", done.said, out["result"]["path"].as_str().unwrap_or_default()));
        } else {
            out["files"] = json!([made["file"]]);
        }
    }
    readable(&mut out["result"]);
    Ok(out)
}

pub fn call(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (t, act) = chosen(name, args)?;
    let action = act.map_or("", |a| a.name);
    let asks = act.is_some_and(|a| a.asks);
    if asks && outside {
        return Err(tell(format!("`{action}` works only in a conversation inside the app, where the user can approve it")));
    }
    let env = app.env();
    let mut c = app.db()?;
    // Reading may wait for the model, so it does not hold the file.
    if t.reads || acts::only_reads(t.name, action) {
        let done = acts::look(app, &Cx { c: &c, now: clock::now(), env: &env }, t.name, action, args)?;
        return finish(app, done, outside);
    }
    let tx = c.transaction()?;
    let done = acts::work(&Cx { c: &tx, now: clock::now(), env: &env }, t.name, action, args)?;
    if asks && given.and_then(Value::as_str) != Some(done.stamp().as_str()) {
        return Err(tell(if given.is_some_and(|g| !g.is_null()) {
            "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    db::bump(&tx)?;
    tx.commit()?;
    finish(app, done, outside)
}

/// What the person reads before allowing a call: the work is done and taken back, so the numbers are the real ones.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let (t, act) = chosen(name, args)?;
    let act = act.filter(|a| a.asks).ok_or_else(|| tell("This needs no approval."))?;
    let env = crate::app::Env { lang: lang.into(), ..app.env() };
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let done = acts::work(&Cx { c: &tx, now: clock::now(), env: &env }, t.name, act.name, args)?;
    tx.rollback()?;
    let rows: Vec<Value> = done.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": done.title, "rows": rows, "stamp": done.stamp() }))
}
