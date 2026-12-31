//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools`.
use crate::rpc::{Fault, Out, USER_ERROR, s};
use crate::{amount, book, others};
use serde_json::{Map, Value, json};

pub const OVERVIEW: &str = "business_overview_overview";
pub const PROFIT: &str = "business_overview_profit";
pub const OWED: &str = "business_overview_receivables";
pub const STOCK: &str = "business_overview_stock";
pub const TODOS: &str = "business_overview_todos";
pub const LOOK: &str = "business_overview_look";
pub const FROM: &str = "business_overview_from_plugins";
pub const EDIT_AMOUNTS: &str = "business_overview_edit_amounts";
pub const EDIT_OWED: &str = "business_overview_edit_receivables";
pub const EDIT_STOCK: &str = "business_overview_edit_stock";
pub const EDIT_TODOS: &str = "business_overview_edit_todos";
pub const EDIT_FROM: &str = "business_overview_edit_from_plugins";
pub const SETTINGS: &str = "business_overview_settings";
pub const SAMPLE: &str = "business_overview_sample";

pub const TODOS_MOST: usize = 20;

/// A tool that changes nothing the person wrote.
struct Read {
    name: &'static str,
    does: &'static str,
    props: fn() -> Value,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// Leaves something behind.
    makes: bool,
    /// Needs the app: other plugins or a model.
    inside: bool,
}

/// A tool that changes one kind of thing, one of `acts` at a time.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    /// The schema of every argument its actions take, by name.
    props: fn() -> Value,
    acts: &'static [Act],
    /// Needs the app, as in `Read`.
    inside: bool,
}

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    /// The methods of the screen it does the work of. Where it asks, the screen asks as well.
    covers: &'static [&'static str],
    /// Covered too, but the screen does not ask: the person sees the value they write over, or can take it back there.
    seen: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], seen: &[] };

const READS: &[Read] = &[
    Read {
        name: OVERVIEW,
        does: "The company's month: sales, purchases, receivables, stock and labor, operating profit, rates in percent, changes from the month before, signals that stand out, what is missing, the last look at the month and the settings. Its text can be sent as it is. `null` means there is no data, not 0.",
        props: || json!({ "month": latest() }),
        covers: &["state", "summary"],
        makes: false,
        inside: false,
    },
    Read {
        name: PROFIT,
        does: "Monthly amounts by item with sums and profit, at most 12 months.",
        props: || json!({ "from": text("YYYY-MM. Without it, five months before `to`."), "to": latest(), "group": one(&book::GROUPS, "Only this group.") }),
        covers: &["month.get", "table"],
        makes: false,
        inside: false,
    },
    Read {
        name: OWED,
        does: "What customers owe: balance, share in percent, days since the oldest unpaid part, change and six months of balances.",
        props: || json!({ "month": latest(), "customer": text("Only names with this in them.") }),
        covers: &["table"],
        makes: false,
        inside: false,
    },
    Read {
        name: STOCK,
        does: "Stock by product: quantity, amount, safety stock, marks and six months of quantities.",
        props: || {
            let only = one(&["low", "check"], "`low`: less than the safety stock. `check`: left out of the sum, or the amount is not quantity by price.");
            json!({ "month": latest(), "product": text("Only names with this in them."), "only": only })
        },
        covers: &["table"],
        makes: false,
        inside: false,
    },
    Read { name: TODOS, does: "Things to do, the open ones first.", props: || json!({}), covers: &["state"], makes: false, inside: false },
    Read {
        name: FROM,
        does: "What the user's Sales ledger, Payroll and Inventory plugins know about a month: sales, receivables, gross pay and stock that are not in it yet or differ. Nothing is put in by looking. `yours`: what the user wrote here instead.",
        props: || json!({ "month": latest() }),
        covers: &["others.read"],
        makes: false,
        inside: true,
    },
    Read {
        name: LOOK,
        does: "Looks at a month with the app's AI model: a summary, the likely reasons, and up to three things to do first. The result stays on the screen too. Can take a minute.",
        props: || json!({ "month": latest() }),
        covers: &["look"],
        makes: true,
        inside: true,
    },
];

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_AMOUNTS,
        does: "Changes the monthly amounts of the company and its number of employees. Amounts are without VAT, as plain numbers in the currency of the data (12000, not \"12,000 won\"). Purchases are not cost of goods sold. Never store pay by employee.",
        props: || {
            let mut p = common();
            p["group"] = one(&book::GROUPS, "`purchase` is what was bought in the month. `cogs` is the cost of the goods that were sold: only this one goes into profit. They are not the same; ask when it is not clear. `labor` is wages and benefits, `other` the rest of the operating expenses.");
            p["lines"] = many(json!({ "name": text("Up to 80 characters."), "amount": number("Without VAT, in the usual unit of the currency.") }), &["name", "amount"], book::LINES_MAX, "Detail lines, not their totals. Never one employee's name or pay: give the pay of all as one line.");
            p["none"] = flag("The company has nothing in this group this month: it counts as 0. `false` takes that back.");
            p["people"] = json!({ "type": "integer", "minimum": 0, "maximum": book::PEOPLE_MAX, "description": "Number of employees." });
            p["amount"] = number("Without VAT.");
            p
        },
        acts: &[
            Act { name: "put_amounts", does: "Puts in one group of a month's amounts, the number of employees, or that the group is not there this month (`none`). When the group is there already, nothing is put in without `merge`: the answer tells what is there.", needs: &["month"], may: &["group", "lines", "none", "people", "merge"], covers: &["month.save", "none.set"], ..ACT },
            Act { name: "replace_amounts", does: "Takes the place of all lines of the group in that month.", needs: &["month", "group", "lines"], asks: true, seen: &["month.save"], ..ACT },
            Act { name: "edit_line", does: "Corrects one line. Give only what changes: `new_name`, `amount`.", needs: &["name"], may: &["month", "group", "new_name", "amount"], asks: true, seen: &["month.save"], ..ACT },
            Act { name: "delete", does: "Removes lines by `names`, a `group`, or all amounts of the month.", needs: &["month"], may: &["group", "names"], asks: true, covers: &["month.delete"], ..ACT },
            Act { name: "delete_month", does: "Removes everything of the month, with its receivables and its stock.", needs: &["month"], asks: true, covers: &["month.delete"], ..ACT },
        ],
        inside: false,
    },
    Edit {
        name: EDIT_OWED,
        does: "Changes what customers owe. Balances are plain numbers in the currency of the data (12000, not \"12,000 won\").",
        props: || {
            let mut p = common();
            p["customers"] = many(json!({ "name": text("Customer."), "balance": number("What is still owed. Negative when it was paid ahead."), "oldest": text("YYYY-MM-DD of the oldest part that is not paid yet.") }), &["name", "balance"], book::OWED_MAX, "One line for each customer.");
            p["balance"] = number("What the customer still owes.");
            p["oldest"] = text("YYYY-MM-DD, or empty for none.");
            p
        },
        acts: &[
            Act { name: "put_receivables", does: "Puts in what customers owe as of a day. When the month has receivables already, nothing is put in without `merge`: the answer tells what is there.", needs: &["customers"], may: &["month", "as_of", "merge"], covers: &["receivable.save"], ..ACT },
            Act { name: "replace_receivables", does: "Takes the place of all receivables of that month.", needs: &["customers"], may: &["month", "as_of"], asks: true, ..ACT },
            Act { name: "edit_line", does: "Corrects one line. Give only what changes: `new_name`, `balance`, `oldest`.", needs: &["name"], may: &["month", "new_name", "balance", "oldest"], asks: true, seen: &["receivable.save"], ..ACT },
            Act { name: "set_as_of", does: "Corrects the day the receivables of a month are of.", needs: &["month", "as_of"], covers: &["as_of.set"], ..ACT },
            Act { name: "delete", does: "Removes lines by `names`, or all receivables of the month.", needs: &["month"], may: &["names"], asks: true, covers: &["receivable.delete", "month.delete"], ..ACT },
        ],
        inside: false,
    },
    Edit {
        name: EDIT_STOCK,
        does: "Changes the stock. Amounts are without VAT, as plain numbers in the currency of the data (12000, not \"12,000 won\").",
        props: || {
            let mut p = common();
            let not_stock = "A service, delivery or anything else that is not kept on a shelf.";
            p["products"] = many(json!({ "name": text("Product."), "quantity": number("Can be negative."), "price": number("Paid for one."), "amount": number("Only when the table has an amount apart from quantity by price."), "safety_stock": number("The least that should be there."), "not_stock": flag(not_stock) }), &["name", "quantity"], book::STOCK_MAX, "One line for each product.");
            p["quantity"] = number("Of the product.");
            p["price"] = number("Paid for one.");
            p["amount"] = number("Of a product when it is not quantity by price.");
            p["items"] = many(json!({ "name": text("Product."), "safety_stock": { "type": ["number", "null"], "description": "null removes it." }, "not_stock": { "type": "boolean" } }), &["name"], 500, "Products that are in the stock.");
            p
        },
        acts: &[
            Act { name: "put_stock", does: "Puts in the stock as of a day. When the month has stock already, nothing is put in without `merge`: the answer tells what is there.", needs: &["products"], may: &["month", "as_of", "merge"], covers: &["stock.save"], ..ACT },
            Act { name: "replace_stock", does: "Takes the place of the whole stock of that month.", needs: &["products"], may: &["month", "as_of"], asks: true, ..ACT },
            Act { name: "edit_line", does: "Corrects one line. Give only what changes: `new_name`, `quantity`, `price`, `amount`.", needs: &["name"], may: &["month", "new_name", "quantity", "price", "amount"], asks: true, seen: &["stock.save"], ..ACT },
            Act { name: "set_as_of", does: "Corrects the day the stock of a month is of.", needs: &["month", "as_of"], covers: &["as_of.set"], ..ACT },
            Act { name: "set_items", does: "Sets safety stock and what is not stock, for every month.", needs: &["items"], covers: &["item.set"], ..ACT },
            Act { name: "delete", does: "Removes lines by `names`, or the whole stock of the month.", needs: &["month"], may: &["names"], asks: true, covers: &["stock.delete", "month.delete"], ..ACT },
        ],
        inside: false,
    },
    Edit {
        name: EDIT_TODOS,
        does: "Changes the things to do.",
        props: || {
            let todo = json!({ "id": { "type": "integer", "description": "To change one." }, "title": text("Up to 80 characters. Needed for a new one."), "body": text("Up to 300 characters."), "month": text("YYYY-MM it is about."), "done": { "type": "boolean" } });
            json!({
                "todos": { "type": "array", "minItems": 1, "maxItems": TODOS_MOST, "items": schema(todo, &[]) },
                "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 100, "description": format!("Of to-dos, from {TODOS}.") },
                "month": text("YYYY-MM of the look."),
                "n": { "type": "integer", "minimum": 1, "description": "Which of its things to do, from 1." },
            })
        },
        acts: &[
            Act { name: "add_todos", does: "Adds things to do.", needs: &["todos"], covers: &["todo.add"], ..ACT },
            Act { name: "keep_look", does: "Adds one of the things to do from the last look at a month. The screen shows it as kept.", needs: &["month", "n"], covers: &["look.keep"], ..ACT },
            Act { name: "update_todos", does: "Changes to-dos by `id`, or finishes them with `done`.", needs: &["todos"], covers: &["todo.update"], ..ACT },
            Act { name: "delete_todos", does: "Removes to-dos.", needs: &["ids"], asks: true, covers: &["todo.delete"], ..ACT },
        ],
        inside: false,
    },
    Edit {
        name: EDIT_FROM,
        does: "Puts what the user's other plugins know into a month, or notes that the user keeps their own number.",
        props: || {
            let lists = others::SOURCES.map(|x| x.list);
            let stays = json!({ "type": "array", "items": { "type": "string" }, "description": "Needed when `yours` is not null: names of its lines that stay next to the value. Empty: the value takes the place of all of them. Ask the user which." });
            json!({ "month": month(), "values": many(json!({ "value": { "type": "string", "enum": lists }, "stays": stays }), &["value"], lists.len(), "Values from other plugins."),
                "value": one(&lists, "One value from another plugin."), "on": flag("`false` takes it back.") })
        },
        acts: &[
            Act { name: "take_from_plugins", does: "Puts in values that business_overview_from_plugins showed.", needs: &["month", "values"], asks: true, seen: &["others.take"], ..ACT },
            Act { name: "keep_own", does: "Notes that the user keeps their own number, so the screen no longer puts the other one first.", needs: &["month", "value", "on"], covers: &["others.decline"], ..ACT },
        ],
        inside: true,
    },
    Edit {
        name: SETTINGS,
        does: "Changes the settings.",
        props: || json!({ "currency": { "type": "string", "enum": amount::CURRENCIES }, "old_days": { "type": "integer", "minimum": 30, "maximum": 365 } }),
        acts: &[Act { name: "change_settings", does: "Changes the currency (only while there are no amounts) or after how many days a receivable is old.", may: &["currency", "old_days"], asks: true, seen: &["settings.save"], ..ACT }],
        inside: false,
    },
    Edit {
        name: SAMPLE,
        does: "The made-up company to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load_sample", does: "Puts in a made-up company. Only while there is no data.", covers: &["sample.load"], ..ACT },
            Act { name: "clear_sample", does: "Removes the months of the made-up company.", asks: true, covers: &["sample.clear"], ..ACT },
        ],
        inside: false,
    },
];

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("clock.set", "Puts another day in place of today, for the pictures of the plugin's page and the tests. No button does it."),
    ("undo", "Takes back what the person has just put in on the screen, until the next change. The assistant puts the old values back with the tool that changes them."),
    ("month.check", "Adds up what the person is typing, before it is saved. The assistant gets the sums from business_overview_profit once it is saved."),
    ("draft.save", "Keeps the text the person is writing in the box to paste into."),
    ("read", "Has a model read the pasted text for the person to look over. The assistant reads a table it was given itself and puts the numbers in with the tools that change amounts, receivables and stock."),
    ("read.stop", "Stops that reading."),
    ("draft.update", "Works out what was read again while the person corrects it, before it is put in."),
    ("draft.drop", "Throws away what was read before the person put it in, or goes back to the text."),
    ("apply", "Puts in what was read and looked over on the screen. The assistant puts numbers in with the tools that change amounts, receivables and stock."),
];
/// Of those, what a person must allow.
const LEFT_OUT_ASKS: &[&str] = &["draft.drop"];

/// One table of the storage. `why` says what no tool reads or changes.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: &[Table] = &[
    Table { name: "settings", reads: &[OVERVIEW, FROM], changes: &[SETTINGS, EDIT_FROM, SAMPLE], why: "It also holds the text a person pasted and is still looking over. The assistant is given such a text in the conversation and puts it in itself." },
    Table { name: "lines", reads: &[PROFIT, OVERVIEW], changes: &[EDIT_AMOUNTS, EDIT_FROM, SAMPLE], why: "" },
    Table { name: "nones", reads: &[PROFIT, OVERVIEW], changes: &[EDIT_AMOUNTS, EDIT_FROM, SAMPLE], why: "" },
    Table { name: "people", reads: &[OVERVIEW, PROFIT], changes: &[EDIT_AMOUNTS, SAMPLE], why: "" },
    Table { name: "lists", reads: &[OWED, STOCK, OVERVIEW], changes: &[EDIT_OWED, EDIT_STOCK, EDIT_AMOUNTS, EDIT_FROM, SAMPLE], why: "" },
    Table { name: "receivables", reads: &[OWED, OVERVIEW], changes: &[EDIT_OWED, EDIT_AMOUNTS, EDIT_FROM, SAMPLE], why: "" },
    Table { name: "stock", reads: &[STOCK, OVERVIEW], changes: &[EDIT_STOCK, EDIT_AMOUNTS, EDIT_FROM, SAMPLE], why: "" },
    Table { name: "items", reads: &[STOCK], changes: &[EDIT_STOCK, SAMPLE], why: "" },
    Table { name: "todos", reads: &[TODOS], changes: &[EDIT_TODOS, SAMPLE], why: "" },
    Table { name: "looks", reads: &[OVERVIEW], changes: &[LOOK, EDIT_TODOS, EDIT_AMOUNTS, EDIT_OWED, EDIT_STOCK, SAMPLE], why: "" },
    Table { name: "taken", reads: &[OVERVIEW, FROM], changes: &[EDIT_FROM, EDIT_AMOUNTS, EDIT_OWED, EDIT_STOCK, SAMPLE], why: "" },
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- schemas ----------

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn one(list: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": list, "description": about })
}

fn many(item: Value, need: &[&str], most: usize, about: &str) -> Value {
    json!({ "type": "array", "items": schema(item, need), "minItems": 1, "maxItems": most, "description": about })
}

fn latest() -> Value {
    text("YYYY-MM. Without it, the latest month with data.")
}

fn month() -> Value {
    text("YYYY-MM. Not later than this month.")
}

/// What the tools for amounts, receivables and stock have in common.
fn common() -> Value {
    json!({
        "month": month(),
        "merge": flag("When there is data already: lines of the same name take the new value, the others stay. Ask the user first."),
        "as_of": text("YYYY-MM-DD of the balance, inside the month. Without it, the end of `month` or today."),
        "name": text("Name of the line as it is now."),
        "names": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "Names of the lines." },
        "new_name": text("The corrected name."),
    })
}

// ---------- what the app is told ----------

impl Read {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "inputSchema": schema((self.props)(), &[]), "annotations": { "readOnlyHint": !self.makes }, "covers": self.covers })
    }
}

impl Act {
    fn line(&self) -> String {
        let named = |says: &str, all: &[&str]| if all.is_empty() { String::new() } else { format!(" {says} `{}`.", all.join("`, `")) };
        format!("- `{}`: {}{}{}{}", self.name, self.does, named("Needs", self.needs), named("Takes", self.may), if self.asks { " The user approves it on a card." } else { "" })
    }
}

impl Edit {
    /// None where nothing is left to do: outside the app no card can be shown.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() || outside && self.inside {
            return None;
        }
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let lines: Vec<String> = acts.iter().map(|a| a.line()).collect();
        let mut edit = json!({ "name": self.name, "description": format!("{}\n{}", self.does, lines.join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": sorted(acts.iter().flat_map(|a| a.covers.iter().chain(a.seen)).copied()) });
        if !asking.is_empty() {
            edit["ask"] = json!(asking);
        }
        Some(edit)
    }

    /// The action asked for, with everything it needs and nothing it does not take.
    pub fn act(&self, args: &Value, outside: bool) -> Out<&'static Act> {
        let name = s(args, "action");
        let Some(act) = self.acts.iter().find(|a| a.name == name) else {
            return Err(tell(format!("`action` of {} must be one of: {}", self.name, self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))));
        };
        if outside && (act.asks || self.inside) {
            return Err(tell(format!("`{name}` works only in a conversation inside the app")));
        }
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), text(""))]);
        for k in act.needs.iter().chain(act.may) {
            props.insert(k.to_string(), all[*k].clone());
        }
        fits(&schema(Value::Object(props), act.needs), args, "", &format!("`{name}` of {}", self.name))?;
        Ok(act)
    }
}

fn sorted<'a>(all: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut all: Vec<&str> = all.collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// `outside`: for assistants outside the app, where no card can be shown and no other plugin or model is there to ask.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = READS.iter().filter(|r| !outside || !r.inside).map(Read::json).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let asks = sorted(EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).chain(LEFT_OUT_ASKS).copied());
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

// ---------- what a call may hold ----------

/// Some assistants send every argument there is, with null for those they do not mean. It stays only where the schema gives it a meaning.
fn meant(of: &Value, v: &Value) -> Value {
    let gives = |of: &Value| of["type"].as_array().is_some_and(|t| t.iter().any(|t| t == "null"));
    match v {
        Value::Object(o) => o.iter().map(|(k, v)| (k, &of["properties"][k], v)).filter(|(_, p, v)| !v.is_null() || gives(p)).map(|(k, p, v)| (k.clone(), meant(p, v))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(|v| meant(&of["items"], v)).collect(),
        other => other.clone(),
    }
}

pub fn meant_for(name: &str, args: &Value) -> Value {
    let tool = list(false).into_iter().find(|t| t["name"] == name).unwrap_or_default();
    if args.is_null() { json!({}) } else { meant(&tool["inputSchema"], args) }
}

/// Refuses what a reading tool does not take.
pub fn may_read(name: &str, args: &Value, outside: bool) -> Out<()> {
    let tool = READS.iter().find(|r| r.name == name && !(outside && r.inside)).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    fits(&schema((tool.props)(), &[]), args, "", name)
}

/// Refuses what the schema does not take: an argument nobody reads would look as if it had been followed.
/// `at` is where `v` stands in the call, and empty for the call itself.
fn fits(of: &Value, v: &Value, at: &str, call: &str) -> Out<()> {
    let here = if at.is_empty() { call.to_string() } else { format!("`{at}`") };
    let no = |why: String| Err(tell(format!("{here} {why}. Nothing was done.")));
    let is = |kind: &str| match kind {
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => false,
    };
    let kinds: Vec<&str> = of["type"].as_str().into_iter().chain(of["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(k)) {
        return no(format!("must be of type {}", kinds.join(" or ")));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        return no(format!("must be one of: {}", all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
    }
    if let Some(n) = v.as_i64() {
        let (least, most) = (of["minimum"].as_i64().unwrap_or(i64::MIN), of["maximum"].as_i64().unwrap_or(i64::MAX));
        if !(least..=most).contains(&n) {
            return no(if most == i64::MAX { format!("must be {least} or more") } else { format!("must be from {least} to {most}") });
        }
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (of["minItems"].as_u64().unwrap_or(0) as usize, of["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
        if !(least..=most).contains(&list.len()) {
            return no(if most == usize::MAX { format!("must hold {least} or more") } else { format!("must hold {least} to {most}") });
        }
        for (n, one) in list.iter().enumerate() {
            fits(&of["items"], one, &format!("{at}[{n}]"), call)?;
        }
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    for (k, one) in given {
        match of["properties"].get(k) {
            Some(p) => fits(p, one, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, call)?,
            None => return no(format!("takes no `{k}`")),
        }
    }
    match of["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v.get(*k).is_none()) {
        Some(k) => no(format!("needs `{k}`")),
        None => Ok(()),
    }
}
