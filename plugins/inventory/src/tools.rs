//! What an assistant can do here: the same data and actions as the screen, one tool for each kind of thing. The card and
//! the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::acts::{self, Done};
use crate::app::{App, Cx};
use crate::rpc::{Out, Rpc};
use crate::shape::{self, schema, tell, ticks};
use crate::{clock, db};
use serde_json::{Map, Value, json};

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

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false, covers }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

struct Edit {
    name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

struct Look {
    name: &'static str,
    about: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    covers: &'static [&'static str],
}

pub const FIND: &str = "inventory_find";
pub const LOW: &str = "inventory_low";
pub const HISTORY: &str = "inventory_history";
pub const SUMMARY: &str = "inventory_summary";
pub const DRAFTS: &str = "inventory_drafts";
pub const ATTRIBUTES: &str = "inventory_attributes";
pub const PARTNERS: &str = "inventory_partners";
pub const SUGGEST: &str = "inventory_suggest_safety";
pub const OWN_ITEMS: &str = "inventory_own_items";
pub const ON_DAY: &str = "inventory_on_day";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = [OWN_ITEMS, ON_DAY];

pub const RECORD: &str = "inventory_record";
pub const EDIT_DRAFTS: &str = "inventory_edit_drafts";
pub const EDIT_ITEMS: &str = "inventory_edit_items";
pub const EDIT_SAFETY: &str = "inventory_edit_safety";
pub const EDIT_ATTRIBUTES: &str = "inventory_edit_attributes";
pub const EDIT_PARTNERS: &str = "inventory_edit_partners";
pub const SETTINGS: &str = "inventory_settings";
pub const SAMPLE: &str = "inventory_sample";
pub const EXPORT: &str = "inventory_export";

const HEAD: &[&str] = &["partner", "at", "memo"];

static LOOKS: [Look; 10] = [
    Look {
        name: FIND,
        about: "Finds items with their stock, safety stock and status (low, soon, over, ok). Every word of `text` must be in the name, SKU, barcode, an attribute or a price. One item alone comes with its latest records and what was changed about it, and so does the one with `id`, deleted or not. Use it first to turn a name into an id. `sample`: made up, to look around with.",
        needs: &[],
        may: &["id", "text", "in_stock", "status", "deleted", "skip", "limit"],
        covers: &["state", "item.get", "item.log", "items.deleted"],
    },
    Look {
        name: LOW,
        about: "What is running out: `low` is at or under the safety stock, `soon` up to 1.2 times it, `over` more than 3 times it. `gap` is the stock less the safety stock. Items without a safety stock are not here. `alarm`: whether the daily notice about them is on, and its times.",
        needs: &[],
        may: &[],
        covers: &["state", "glance"],
    },
    Look {
        name: HISTORY,
        about: "Records of stock in, stock out and adjustments, the newest first. With `id`, one record with its lines, attached files and versions; `version` shows an old one. Deleted records come only with `changed`: [\"deleted\"].",
        needs: &[],
        may: &["id", "version", "from", "to", "items", "kinds", "partners", "tags", "memo_has", "changed", "sort", "skip", "limit"],
        covers: &["tx.list", "tx.get"],
    },
    Look { name: SUMMARY, about: "For a period, how many of each item came in, went out and were corrected, and the stock at its end. Without days, all time.", needs: &[], may: &["from", "to", "daily"], covers: &["summary"] },
    Look { name: DRAFTS, about: "Records of stock in, out or an adjustment that are saved for later, with their lines. They do not change the stock until they are finished.", needs: &[], may: &["kind"], covers: &["drafts.list"] },
    Look { name: ATTRIBUTES, about: "What is kept about every item besides its name, codes and prices: category, brand, size. In the order of the screen, with ids, their kind and how many items have a value.", needs: &[], may: &[], covers: &["state"] },
    Look { name: PARTNERS, about: "Suppliers, whom goods come from, and customers, whom they go to, with ids, phone, email, address and note. Every word of `text` must be in one of these.", needs: &[], may: &["text", "partner_kind", "deleted"], covers: &["state"] },
    Look { name: SUGGEST, about: "Works out a safety stock for each item: a week of what went out on average in the last 30 days. A model leaves out what went out only once, such as an event. Nothing is saved.", needs: &[], may: &["items"], covers: &["safety.suggest"] },
    Look { name: OWN_ITEMS, about: "The person's own items with their current stock, by name, without the sample: what another plugin picks an item from. Every word of `text` must be in the name, SKU or barcode. At most 50, 20 without `limit`. `total` is how many fit. `detail` tells items of one name apart.", needs: &[], may: &["text", "limit"], covers: &[] },
    Look { name: ON_DAY, about: "All of the person's own items at the end of one day with what they cost to buy, without the sample. `price` is null when none is written, and `amount` is the stock by the price. `currency` is null, since prices are written without one. `unknown`: how many more items have a stock that cannot be told for that day.", needs: &["day"], may: &[], covers: &[] },
];

static EDITS: [Edit; 9] = [
    Edit { name: RECORD, does: "Changes the records that inventory_history gives, and with them the stock. The answer has the stock before and after for each item and the items that are low now.", acts: &[
        act("in", "Goods came in. `quantity` is how many.", &["lines"], HEAD, &["tx.save"]),
        act("out", "Goods went out. Refused when it is more than there is.", &["lines"], HEAD, &["tx.save"]),
        act("adjust", "The stock was counted. `quantity` is the new stock, not the difference.", &["lines"], &["at", "memo"], &["tx.save"]),
        // One save of the screen does this, `edit` and the ones above, so `tx.save` stands there and is not asked about.
        asks(act("out_over", "Goods went out, more than there is: the stock falls below 0.", &["lines"], HEAD, &[])),
        asks(act("edit", "Changes what is given in a record of the past and leaves the rest. `lines` replaces all lines. Every stock after it is worked out again.", &["id"], &["lines", "partner", "at", "memo", "files"], &[])),
        asks(act("delete", "Takes a record out of the stock. This cannot be undone.", &["id"], &["reason"], &["tx.delete"])),
        asks(act("revert", "Goes back to what a record said in an older `version`.", &["id", "version"], &[], &["tx.revert"])),
    ] },
    Edit { name: EDIT_DRAFTS, does: "Changes the drafts that inventory_drafts gives. Only finishing one changes the stock.", acts: &[
        act("save", "Makes one of a `kind`, or changes what is given in the one with `id`. A quantity may be null.", &[], &["id", "kind", "lines", "partner", "at", "memo"], &["draft.save"]),
        act("finish", "Turns them into records, all or none.", &["ids"], &[], &["drafts.finish"]),
        // The screen finishes both with one method.
        asks(act("finish_over", "The same when more goes out than there is.", &["ids"], &[], &[])),
        asks(act("delete", "Deletes them for good.", &["ids"], &[], &["drafts.delete"])),
    ] },
    Edit { name: EDIT_ITEMS, does: "Adds, changes and removes items. The stock is changed only by inventory_record.", acts: &[
        act("add", "Adds 1 to 100 items, all or none. `initial` is the stock they start with.", &["new_items"], &["same_barcode_ok"], &["item.save", "items.add_many"]),
        act("add_options", "Adds an item for every combination of the values in `options`, 100 at most.", &["name", "options"], &["buy", "sell", "safety", "initial", "attributes"], &["items.add_many"]),
        act("edit", "Changes the given fields of one item.", &["item"], &["name", "sku", "barcode", "buy", "sell", "safety", "attributes", "remove_photo", "same_barcode_ok"], &["item.save", "fill.apply"]),
        asks(act("edit_many", "Sets the same value on several items.", &["items", "set"], &[], &["items.bulk_set", "import.apply"])),
        act("make_barcodes", "Gives a new barcode to those of the items that have none.", &["items"], &[], &["item.codes"]),
        asks(act("delete", "Deletes items. Their records stay and they can be restored.", &["items"], &[], &["items.delete"])),
        act("restore", "Brings deleted items back, by their ids.", &["ids"], &[], &["items.restore"]),
    ] },
    Edit { name: EDIT_SAFETY, does: "The stock below which an item counts as running out. inventory_low and inventory_find show it.", acts: &[
        act("set", "Sets it for each item. null means not set, which is not the same as 0.", &["rows"], &[], &["safety.save"]),
    ] },
    Edit { name: EDIT_ATTRIBUTES, does: "Changes the attributes that inventory_attributes gives. The value of one item is changed with inventory_edit_items.", acts: &[
        act("add", "Adds an attribute.", &["name", "attr_kind"], &[], &["attrs.save"]),
        act("rename", "Renames one.", &["id", "name"], &[], &["attrs.save"]),
        act("order", "Puts them in this order. Those that are not named come after.", &["ids"], &[], &["attrs.order"]),
        asks(act("delete", "Deletes one with its values in all items. This cannot be undone.", &["id"], &[], &["attrs.delete"])),
    ] },
    Edit { name: EDIT_PARTNERS, does: "Changes the suppliers and customers that inventory_partners gives.", acts: &[
        act("add", "Adds a partner.", &["name", "partner_kind"], &["phone", "email", "address", "memo", "same_name_ok"], &["partner.save"]),
        act("edit", "Changes the given fields of one.", &["id"], &["name", "partner_kind", "phone", "email", "address", "memo", "same_name_ok"], &["partner.save"]),
        asks(act("delete", "Deletes partners. Old records still name them, and they can be restored.", &["ids"], &[], &["partners.delete"])),
        act("restore", "Brings deleted partners back.", &["ids"], &[], &["partners.restore"]),
    ] },
    Edit { name: SETTINGS, does: "The user's choices for the whole inventory. inventory_low gives them as `alarm`.", acts: &[
        act("set_alarm", "Turns the daily notice about low stock on or off and sets its times. It comes only while the app is open.", &["on"], &["times"], &["alarm.save"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up items and records to look around with.", acts: &[
        act("load", "Adds them.", &[], &[], &["sample.load"]),
        asks(act("clear", "Removes them. What the person changed or wrote stays.", &[], &[], &["sample.clear"])),
    ] },
    Edit { name: EXPORT, does: "Makes a file. In the app it goes to the Downloads folder. A PDF of a record can be made only on the screen: in History, open the record, then More and PDF.", acts: &[
        act("items", "An Excel file of the items with their stock.", &[], &["items"], &["export"]),
        act("history", "The records, narrowed the same way as in inventory_history.", &[], &["from", "to", "items", "kinds", "partners", "tags", "memo_has", "changed", "sort"], &["export"]),
        act("low", "What is low, soon low or too much.", &[], &[], &["export"]),
        act("summary", "Totals by item, or by day with `daily`.", &[], &["from", "to", "daily"], &["export"]),
        act("partners", "Suppliers and customers.", &[], &["partner_kind"], &["export"]),
        act("drafts", "The drafts with their lines.", &[], &["kind"], &["export"]),
        act("tx", "One record.", &["id"], &[], &["export"]),
        act("file", "A file attached to a record or kept with an item, by the id of the file.", &["id"], &[], &["file.save"]),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 15] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("photos", "The pictures of items as the screen draws them. Which item has one is in inventory_find."),
    ("files.add", "Takes in a file or a photo the person has picked or dropped on the screen. A tool call has no file to give."),
    ("file.data", "The small picture of an attached file beside its name. inventory_export takes the file out."),
    ("tx.check", "Works out the stock beside each line while the person types. The answer of inventory_record says the same."),
    ("alarm.test", "Shows the notice once, for the person to see what it looks like. What it would say is in inventory_low."),
    ("read.text", "Has a model find items and quantities in a pasted text. The assistant reads the text itself and calls inventory_record."),
    ("import.read", "Takes the cells of a file the person has picked onto the screen. The assistant reads a file itself and calls inventory_edit_items, inventory_edit_safety or inventory_record."),
    ("import.map", "Has a model match the columns of that file. The assistant does so itself."),
    ("import.check", "Marks the wrong cells of that file on the screen. The tools check what they are given in the same way."),
    ("import.template", "An empty sheet for the person to fill in and bring back to the screen."),
    ("fill.suggest", "Has a model propose values for empty attributes. The assistant thinks of them itself and calls inventory_edit_items."),
    ("export.pdf", "Puts pages the screen has drawn into a PDF: only the screen has the letters of every language."),
    ("ui.save", "How the person has set up the screen: columns that are hidden, rows on a page, the folded menu."),
    ("sample.info", "Counts what clearing the sample would remove, for the question on the screen. The card of inventory_sample shows it."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
type Table = (&'static str, &'static [&'static str], &'static [&'static str], &'static str);
const DATA: [Table; 12] = [
    ("settings", &[LOW], &[SETTINGS], "It also holds what is the plugin's own: the language and settings of the app, a counter of changes, which notices were sent, and how the screen is set up."),
    ("items", &[FIND, LOW, OWN_ITEMS, ON_DAY], &[EDIT_ITEMS, EDIT_SAFETY, SAMPLE], ""),
    ("attrs", &[ATTRIBUTES], &[EDIT_ATTRIBUTES, SAMPLE], ""),
    ("item_values", &[FIND], &[EDIT_ITEMS, EDIT_ATTRIBUTES, SAMPLE], ""),
    ("item_log", &[FIND], &[EDIT_ITEMS, EDIT_SAFETY], "The plugin writes a line with each change of an item. Nobody corrects one."),
    ("partners", &[PARTNERS], &[EDIT_PARTNERS, SAMPLE], ""),
    ("files", &[HISTORY, FIND], &[RECORD, EDIT_ITEMS], "The tools name a file, take it out and take it off. Only the person can hand over a new one, on the screen."),
    ("txs", &[HISTORY, SUMMARY], &[RECORD, EDIT_DRAFTS, SAMPLE], ""),
    ("tx_lines", &[HISTORY, SUMMARY, FIND], &[RECORD, EDIT_DRAFTS, SAMPLE], ""),
    ("tx_files", &[HISTORY], &[RECORD], ""),
    ("tx_versions", &[HISTORY], &[RECORD, EDIT_DRAFTS, SAMPLE], ""),
    ("drafts", &[DRAFTS], &[EDIT_DRAFTS, SAMPLE], ""),
];

fn prop(name: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let whole = |about: &str| json!({ "type": "integer", "description": about });
    let yes = |about: &str| json!({ "type": "boolean", "description": about });
    let number = |about: &str| json!({ "type": "number", "minimum": 0, "description": about });
    let item = json!({ "type": ["integer", "string"], "description": "The id or the SKU of an item." });
    let list = |of: Value, most: usize, about: &str| json!({ "type": "array", "items": of, "minItems": 1, "maxItems": most, "description": about });
    let one_of = |of: &[&str]| json!({ "type": "string", "enum": of });
    let attributes = json!({ "type": "object", "description": "Values by the name of the attribute, such as {\"Brand\": \"X\"}. An empty text clears one. A file is only named, and only cleared.", "additionalProperties": { "type": ["string", "number"] } });
    match name {
        "text" => text("Words to look for."),
        "in_stock" => yes("Only items with a stock above 0."),
        "status" => one_of(&["low", "soon", "over", "ok"]),
        "limit" => json!({ "type": "integer", "minimum": 1, "maximum": acts::MOST, "description": "Default: 50." }),
        "skip" => json!({ "type": "integer", "minimum": 0, "description": "How many of them you have already." }),
        "deleted" => yes("Only deleted ones."),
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
            let mut out = list(schema(props, &["item", "quantity"]), 200, "One line for each item. Only a draft may have none.");
            out["minItems"] = json!(0);
            out
        }
        "at" => text("When it happened, YYYY-MM-DD or YYYY-MM-DD HH:MM. Without it, now. Never in the future."),
        "memo" => text("A note. #words in it are tags."),
        "files" => json!({ "type": "array", "items": { "type": "integer" }, "maxItems": 10, "description": "The ids of the attached files that stay with the record. Without it, all of them." }),
        "remove_photo" => yes("Takes the photo off."),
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
        "phone" => text("The phone number."),
        "email" => text("The email address."),
        "address" => text("The postal address."),
        _ => text(""),
    }
}

fn takes(needs: &[&str], may: &[&str]) -> Value {
    schema(Value::Object(needs.iter().chain(may).map(|k| (k.to_string(), prop(k))).collect()), needs)
}

impl Look {
    fn schema(&self) -> Value {
        let mut out = takes(self.needs, self.may);
        if self.name == OWN_ITEMS {
            out["properties"]["limit"] = json!({ "type": "integer", "minimum": 1, "maximum": crate::share::MOST });
        }
        out
    }

    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.about, "inputSchema": self.schema(), "annotations": { "readOnlyHint": true }, "covers": self.covers })
    }
}

impl Edit {
    /// `None` when nothing is left that needs no card. `outside`: for assistants outside the app, where no card can be shown.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let hidden = if acts.len() < self.acts.len() { " Actions that need the user's approval work only inside the app." } else { "" };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        props.extend(acts.iter().flat_map(|a| a.needs.iter().chain(a.may)).map(|k| (k.to_string(), prop(k))));
        let ask: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut out = json!({
            "name": self.name, "description": format!("{}{hidden}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !ask.is_empty() }, "covers": acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>(),
        });
        if !ask.is_empty() {
            out["ask"] = json!(ask);
        }
        Some(out)
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = LOOKS.iter().map(Look::json).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| _ = t.remove("covers"));
    }
    all
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let mut asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    asks.dedup();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

struct Chosen {
    tool: &'static str,
    act: Option<&'static Act>,
    args: Value,
}

impl Chosen {
    fn action(&self) -> &'static str {
        self.act.map_or("", |a| a.name)
    }

    fn asks(&self) -> bool {
        self.act.is_some_and(|a| a.asks)
    }
}

fn chosen(name: &str, args: &Value, outside: bool) -> Out<Chosen> {
    let mut given = args.as_object().cloned().unwrap_or_default();
    if let Some(l) = LOOKS.iter().find(|l| l.name == name) {
        return Ok(Chosen { tool: l.name, act: None, args: Value::Object(shape::fields(&l.schema(), &given, name, "")?) });
    }
    let e = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let action = given.remove("action");
    let action = action.as_ref().and_then(Value::as_str).unwrap_or_default();
    let a = e.acts.iter().find(|a| a.name == action).ok_or_else(|| tell(format!("`action` must be one of: {}", e.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
    if a.asks && outside {
        return Err(tell(format!("`{action}` works only in a conversation inside the app, where the user can approve it")));
    }
    let args = shape::fields(&takes(a.needs, a.may), &given, action, "")?;
    let changes: Vec<&&str> = a.may.iter().filter(|k| !k.ends_with("_ok")).collect();
    if a.name == "edit" && !changes.iter().any(|k| args.contains_key(**k)) {
        return Err(tell(format!("`edit` needs what to change. It takes: {}", ticks(changes))));
    }
    Ok(Chosen { tool: e.name, act: Some(a), args: Value::Object(args) })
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
    let it = chosen(name, args, outside)?;
    let env = app.env();
    let mut c = app.db()?;
    // Reading may wait for the model, so it does not hold the file.
    if it.act.is_none() || it.tool == EXPORT {
        let done = acts::look(app, &Cx { c: &c, now: clock::now(), env: &env }, it.tool, it.action(), &it.args)?;
        return finish(app, done, outside);
    }
    let tx = c.transaction()?;
    let done = acts::work(&Cx { c: &tx, now: clock::now(), env: &env }, it.tool, it.action(), &it.args)?;
    if it.asks() && given.and_then(Value::as_str) != Some(done.stamp().as_str()) {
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
    let it = chosen(name, args, false)?;
    if !it.asks() {
        return Err(tell("This needs no approval."));
    }
    let env = crate::app::Env { lang: lang.into(), ..app.env() };
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let done = acts::work(&Cx { c: &tx, now: clock::now(), env: &env }, it.tool, it.action(), &it.args)?;
    tx.rollback()?;
    let rows: Vec<Value> = done.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": done.title, "rows": rows, "stamp": done.stamp() }))
}
