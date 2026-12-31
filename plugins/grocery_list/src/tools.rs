//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::aisles::{self, Aisle};
use crate::app::App;
use crate::goods::{AISLES, OTHER};
use crate::list::{self, By, Edited, New, Patch, Tally};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s, user};
use crate::store::{Change, Ctx, DISH_MAX, Item, NAME_MAX, NOTE_MAX, QTY_MAX, clean, letters};
use crate::{amount, day, due, sample};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const VIEW: &str = "grocery_list_view";
const EDIT: &str = "grocery_list_edit";
const BOUGHT: &str = "grocery_list_bought";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [BOUGHT];
const MOST: usize = 80;
/// Things named on a card.
const NAMED: usize = 5;

/// One action of `grocery_list_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    takes: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const ACTS: [Act; 12] = [
    Act { name: "add", does: "Puts 1 to 80 things on the list. Needs `items`, each with `name` and, when known, `qty`, `note`, `mark`, `aisle`, `dish`. Without `aisle` the plugin finds one. A thing already on the list with the same note gets the quantities added up.", takes: &["items"], asks: false },
    Act { name: "update", does: "Changes one thing to buy: `id` and `set` with only the fields to change. Or moves several things to other aisles: `moves`.", takes: &["id", "set", "moves"], asks: false },
    Act { name: "buy", does: "Marks things as bought today. Give one of: `ids`, `all: true` for everything on the list, or `items` with `name` and `qty`. A named thing that is not on the list is recorded as bought today.", takes: &["ids", "all", "items"], asks: false },
    Act { name: "unbuy", does: "Puts bought things back on the list. Needs `ids` from `bought`. Within 12 hours the purchase is taken back; later it is a new thing to buy and the record stays.", takes: &["ids"], asks: false },
    Act { name: "remove", does: "Takes 1 to 80 things off the list without buying them. Needs `ids`.", takes: &["ids"], asks: true },
    Act { name: "refill", does: "Answers a suggestion of what to buy again. Needs `name` and `how`: `later` there is still some, `never` stop suggesting it, `on` suggest it again.", takes: &["name", "how"], asks: false },
    Act { name: "hide_bought", does: "Empties the list of bought things on the screen. The records stay and are still used to tell when to buy again.", takes: &[], asks: false },
    Act { name: "forget", does: "Deletes every record of buying one thing, for good. Needs `name`.", takes: &["name"], asks: true },
    Act { name: "aisles", does: "Changes the aisles. Give one of: `add` a name, `rename` with `id` and `name`, or `order` with the ids of all aisles.", takes: &["add", "rename", "order"], asks: false },
    Act { name: "delete_aisle", does: "Deletes one aisle, whose things move to another fitting one: `aisle`. Or brings back the first aisles with their names and order: `reset: true`.", takes: &["aisle", "reset"], asks: true },
    Act { name: "load_sample", does: "Fills an empty list with made-up things and puts a sample note in the text field.", takes: &[], asks: false },
    Act { name: "clear_sample", does: "Removes the made-up things. The person's own stay.", takes: &[], asks: true },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// What a failure of the shared functions means, in words an assistant can act on.
fn plain(f: Fault) -> Fault {
    let text = match f.1.as_str() {
        "error.full" => "The list holds at most 300 things to buy. Nothing was changed.",
        "error.qty_long" => "A quantity would grow longer than 60 letters when added up. Nothing was changed. Use `update` to set a shorter `qty` first.",
        "error.nothing" => "There is nothing to put on the list. Every item needs a `name`.",
        "error.aisle_empty" => "The name of an aisle must be 1 to 20 letters.",
        "error.aisle_same" => "There is an aisle with this name already. Every aisle needs a name of its own.",
        "error.aisle_full" => "There can be at most 20 aisles. Nothing was changed.",
        "error.aisle_fixed" => "The aisle `other` cannot be renamed or deleted.",
        "error.aisles_changed" => "This does not match the aisles there are now. Read `aisles` from grocery_list_view and use exactly those ids.",
        "error.has_data" => "There are things on the list or purchases already, so the sample was not added.",
        "error.gone" => "There is nothing with this id or name. Read grocery_list_view for what there is.",
        "error.storage" => "The data could not be saved on this computer. Nothing was changed.",
        _ => return f,
    };
    Fault(f.0, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn props() -> Value {
    let text = |max: usize, what: &str| json!({ "type": "string", "maxLength": max, "description": what });
    let mark = json!({ "type": "string", "enum": ["", "must", "maybe"], "description": "`must`: needed for sure. `maybe`: only if there is any or it is cheap. Empty: neither." });
    let aisle = json!({ "type": "string", "description": "The id of an aisle from grocery_list_view." });
    let ids = json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": list::LIST_MAX, "description": "Ids from grocery_list_view." });
    let qty = text(QTY_MAX, "As in a store: `2`, `500 g`, `1 bag`. Leave it out when unknown.");
    let note = text(NOTE_MAX, "A detail such as `low fat`.");
    let set = json!({ "name": text(NAME_MAX, "The new name."), "qty": qty, "note": note, "mark": mark, "aisle": aisle });
    let item = json!({ "name": text(NAME_MAX, "Only the name of the thing."), "qty": qty, "note": note, "mark": mark, "aisle": aisle,
        "dish": text(DISH_MAX, "The dish it is an ingredient of.") });
    json!({
        "items": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(item, &["name"]) },
        "id": { "type": "integer", "description": "Of one thing to buy, from grocery_list_view." },
        "set": schema(set, &[]),
        "moves": { "type": "array", "minItems": 1, "maxItems": list::LIST_MAX, "items": schema(json!({ "id": { "type": "integer" }, "aisle": aisle }), &["id", "aisle"]) },
        "ids": ids,
        "all": { "type": "boolean" },
        "name": text(NAME_MAX, "Of a thing on the list or bought before."),
        "how": { "type": "string", "enum": ["later", "never", "on"] },
        "add": text(aisles::NAME_MAX, "The name of a new aisle."),
        "rename": schema(json!({ "id": aisle, "name": text(aisles::NAME_MAX, "The new name.") }), &["id", "name"]),
        "order": { "type": "array", "items": { "type": "string" }, "description": "The ids of all aisles in the new order. `other` is always last." },
        "aisle": aisle,
        "reset": { "type": "boolean" },
    })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let line = |a: &&Act| format!("- `{}`: {}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" });
    let all = props();
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.takes) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT,
        "description": format!("Changes the grocery list. It cannot order or pay for anything, and it keeps no prices.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let view = "The grocery list: `to_buy` in the order of the aisles, `due` for what has probably run out (`out`) or soon will (`soon`) with the usual gap in days, `bought` for the last 30 things bought, `aisles`, `never` for things not to suggest, `copy` for the list as a text to send, and `sample` for how many rows are made up. With `name`, also every day that thing was bought on. Dates come only from here: never make one up.";
    vec![
        json!({ "name": VIEW, "description": view, "annotations": { "readOnlyHint": true },
            "inputSchema": schema(json!({ "name": { "type": "string", "maxLength": NAME_MAX, "description": "One thing to look up." } }), &[]) }),
        edit,
        json!({ "name": BOUGHT, "annotations": { "readOnlyHint": true }, "inputSchema": schema(json!({ "month": { "type": "string", "description": "YYYY-MM." } }), &["month"]),
            "description": "Everything bought in one calendar month, in the order it was bought, always without the made-up samples. `rows`: `name`, `date`, and `id`, which names the thing and the day and is not an id for grocery_list_edit. It has no prices or quantities. For what to buy, what runs out, or all days one thing was bought on take grocery_list_view." }),
    ]
}

type Work = Box<dyn FnOnce(&mut Change) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn just(work: impl FnOnce(&mut Change) -> Rpc + 'static) -> Plan {
    Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Box::new(work) }
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// A text of at most `max` letters, or None when it was not given.
fn text(v: &Value, at: &str, max: usize) -> Out<Option<String>> {
    let s = match v {
        Value::Null => return Ok(None),
        Value::String(s) => clean(s, usize::MAX),
        Value::Number(n) => n.to_string(),
        _ => return Err(tell(format!("{at} must be a text"))),
    };
    if letters(&s) > max {
        return Err(tell(format!("{at} is {} letters long; at most {max} are kept", letters(&s))));
    }
    Ok(Some(s))
}

fn need(v: &Value, at: &str, max: usize) -> Out<String> {
    text(v, at, max)?.filter(|s| !s.is_empty()).ok_or_else(|| tell(format!("{at} must be a text of 1 to {max} letters")))
}

fn quantity(v: &Value, at: &str) -> Out<Option<String>> {
    let qty = text(v, at, QTY_MAX)?;
    if qty.as_ref().is_some_and(|q| amount::is_zero(q)) {
        return Err(tell(format!("{at} must be more than 0. Leave it out when the quantity is unknown")));
    }
    Ok(qty)
}

fn marked(v: &Value, at: &str) -> Out<Option<String>> {
    match v {
        Value::Null => Ok(None),
        v => v.as_str().and_then(crate::store::mark).map(|m| Some(m.into())).ok_or_else(|| tell(format!("{at} must be `must`, `maybe` or empty"))),
    }
}

fn aisle(v: &Value, at: &str, all: &[Aisle]) -> Out<Option<String>> {
    if v.is_null() {
        return Ok(None);
    }
    let found = v.as_str().and_then(|s| all.iter().find(|a| a.id == s));
    let names = || all.iter().map(|a| format!("{} ({})", a.id, a.name)).collect::<Vec<_>>().join(", ");
    found.map(|a| Some(a.id.clone())).ok_or_else(|| tell(format!("{at} must be the id of an aisle: {}", names())))
}

fn rows<'a>(v: &'a Value, at: &str, max: usize) -> Out<&'a Vec<Value>> {
    v.as_array().filter(|a| (1..=max).contains(&a.len())).ok_or_else(|| tell(format!("`{at}` must be a list of 1 to {max}")))
}

fn ids(v: &Value, max: usize) -> Out<Vec<i64>> {
    if rows(v, "ids", max)?.iter().any(|i| i.as_i64().is_none()) {
        return Err(tell("`ids` must hold whole numbers, the ids from grocery_list_view"));
    }
    Ok(list::ids(v))
}

/// Exactly one of `names`, so an assistant never gets half of what it asked for.
fn one_of<'a>(args: &Value, names: &[&'a str]) -> Out<&'a str> {
    let given: Vec<&str> = names.iter().copied().filter(|n| !args[*n].is_null() && args[*n] != false).collect();
    match given[..] {
        [one] => Ok(one),
        _ => Err(tell(format!("Give exactly one of `{}`", names.join("`, `")))),
    }
}

fn to_buy(x: &Ctx, id: i64) -> Out<Item> {
    match x.item(id)? {
        Some(i) if i.on.is_none() => Ok(i),
        Some(i) => Err(tell(format!("{id} ({}) is bought already. Nothing was changed.", i.name))),
        None => Err(tell(format!("Nothing to buy has the id {id}. Nothing was changed. Read `to_buy` from grocery_list_view."))),
    }
}

fn first(items: &[Item], more: impl Fn(usize) -> String) -> String {
    let mut lines: Vec<String> = items.iter().take(NAMED).map(Item::said).collect();
    if items.len() > NAMED {
        lines.push(more(items.len() - NAMED));
    }
    lines.join("\n")
}

fn names(items: &[Item]) -> String {
    items.iter().map(Item::said).collect::<Vec<_>>().join(", ")
}

fn add(x: &Ctx, args: &Value) -> Out<Plan> {
    let all = aisles::all(x)?;
    let mut news = vec![];
    for (n, r) in rows(&args["items"], "items", MOST)?.iter().enumerate() {
        let at = |k: &str| format!("`items[{n}].{k}`");
        news.push(New {
            name: need(&r["name"], &at("name"), NAME_MAX)?,
            key: None,
            qty: quantity(&r["qty"], &at("qty"))?.unwrap_or_default(),
            note: text(&r["note"], &at("note"), NOTE_MAX)?.unwrap_or_default(),
            mark: marked(&r["mark"], &at("mark"))?.unwrap_or_default(),
            aisle: aisle(&r["aisle"], &at("aisle"), &all)?.filter(|a| a != OTHER).map(|a| (a, By::Ai)),
            dish: text(&r["dish"], &at("dish"), DISH_MAX)?.unwrap_or_default(),
            sample: false,
        });
    }
    Ok(just(move |ch| {
        let mut tally = Tally::default();
        for n in news {
            list::put(ch, &mut tally, n)?;
        }
        let mut out = tally.json(ch.x)?;
        for a in out["added"].as_array_mut().into_iter().flatten() {
            a["aisle"] = json!(ch.x.item(a["id"].as_i64().unwrap_or(0))?.map(|i| i.aisle));
        }
        if let Some(o) = out.as_object_mut() {
            o.remove("undo");
        }
        let n = |k: &str| out[k].as_array().map_or(0, Vec::len);
        done(format!("{} added, {} raised, {} there already.", n("added"), n("raised"), n("same")), out)
    }))
}

fn update(x: &Ctx, args: &Value) -> Out<Plan> {
    let all = aisles::all(x)?;
    if one_of(args, &["set", "moves"])? == "moves" {
        let mut moves = vec![];
        for (n, m) in rows(&args["moves"], "moves", list::LIST_MAX)?.iter().enumerate() {
            let id = m["id"].as_i64().ok_or_else(|| tell(format!("`moves[{n}].id` must be the id of a thing to buy")))?;
            let to = aisle(&m["aisle"], &format!("`moves[{n}].aisle`"), &all)?.ok_or_else(|| tell(format!("`moves[{n}].aisle` is missing")))?;
            moves.push((to_buy(x, id)?.id, to));
        }
        return Ok(just(move |ch| {
            for (id, to) in &moves {
                list::edit(ch, *id, None, &Patch { aisle: Some(to.clone()), ..Patch::default() }, false, By::Told)?;
            }
            done(format!("{} moved.", moves.len()), json!({ "moved": moves.iter().map(|(id, to)| json!({ "id": id, "aisle": to })).collect::<Vec<_>>() }))
        }));
    }
    let id = args["id"].as_i64().ok_or_else(|| tell("`id` must be the id of a thing to buy, from grocery_list_view"))?;
    to_buy(x, id)?;
    let set = &args["set"];
    let patch = Patch {
        name: if set["name"].is_null() { None } else { Some(need(&set["name"], "`set.name`", NAME_MAX)?) },
        qty: quantity(&set["qty"], "`set.qty`")?,
        note: text(&set["note"], "`set.note`", NOTE_MAX)?,
        mark: marked(&set["mark"], "`set.mark`")?,
        aisle: aisle(&set["aisle"], "`set.aisle`", &all)?,
    };
    if patch.name.is_none() && patch.qty.is_none() && patch.note.is_none() && patch.mark.is_none() && patch.aisle.is_none() {
        return Err(tell("`set` must hold at least one of `name`, `qty`, `note`, `mark`, `aisle`"));
    }
    Ok(just(move |ch| match list::edit(ch, id, None, &patch, false, By::Told)? {
        Edited::Saved => {
            let i = to_buy(ch.x, id)?;
            done(format!("Saved: {}.", i.said()), json!({ "item": shown(i.json()) }))
        }
        Edited::Same { other, after } => Err(tell(format!(
            "{} is on the list already with id {}. Nothing was changed. To make them one, set the `qty` of {} to \"{after}\" and remove {id}.",
            other.said(),
            other.id,
            other.id
        ))),
        _ => Err(user("error.gone")),
    }))
}

fn buy(x: &Ctx, args: &Value) -> Out<Plan> {
    let ids = match one_of(args, &["ids", "all", "items"])? {
        "items" => {
            let mut named = vec![];
            for (n, r) in rows(&args["items"], "items", MOST)?.iter().enumerate() {
                let name = need(&r["name"], &format!("`items[{n}].name`"), NAME_MAX)?;
                named.push((name, quantity(&r["qty"], &format!("`items[{n}].qty`"))?.unwrap_or_default()));
            }
            return Ok(just(move |ch| {
                let (mut from_list, mut recorded) = (vec![], vec![]);
                for (name, qty) in named {
                    if list::buy_named(ch, &name, &qty)? { from_list.push(name) } else { recorded.push(name) }
                }
                let said = format!("{} on the list marked as bought, {} not on the list recorded as bought today.", from_list.len(), recorded.len());
                done(said, json!({ "bought": from_list, "recorded": recorded }))
            }));
        }
        "all" if args["all"] == true => list::sorted(x)?.into_iter().map(|i| i.id).collect(),
        "all" => return Err(tell("`all` must be true")),
        _ => ids(&args["ids"], list::LIST_MAX)?,
    };
    if let Some(id) = ids.iter().find_map(|id| x.item(*id).map(|i| i.is_none().then_some(*id)).transpose()).transpose()? {
        return Err(tell(format!("Nothing has the id {id}. Nothing was changed. Read `to_buy` from grocery_list_view.")));
    }
    Ok(just(move |ch| {
        let got = list::buy(ch, &ids)?;
        let past = ids.len() - got.len();
        let also = if past > 0 { format!(" {past} had been bought already.") } else { String::new() };
        done(format!("{} bought: {}.{also}", got.len(), names(&got)), json!({ "bought": got.iter().map(|i| i.id).collect::<Vec<_>>(), "already": past }))
    }))
}

fn unbuy(x: &Ctx, args: &Value) -> Out<Plan> {
    let ids = ids(&args["ids"], MOST)?;
    for id in &ids {
        match x.item(*id)? {
            Some(i) if i.on.is_some() => {}
            Some(i) => return Err(tell(format!("{id} ({}) is on the list already. Nothing was changed.", i.name))),
            None => return Err(tell(format!("Nothing bought has the id {id}. Nothing was changed. Read `bought` from grocery_list_view."))),
        }
    }
    Ok(just(move |ch| {
        let back = ids.iter().map(|id| list::unbuy(ch, *id)).collect::<Out<Vec<_>>>()?;
        done(format!("{} back on the list: {}.", back.len(), back.join(", ")), json!({ "names": back }))
    }))
}

/// A thing the person has had on the list, by any of its names.
fn known(x: &Ctx, args: &Value) -> Out<(String, String)> {
    let name = need(&args["name"], "`name`", NAME_MAX)?;
    let key = x.key(&name);
    let name = due::name(x, &key).map_err(|f| if f.1 == "error.gone" { tell(format!("\"{name}\" was never on the list or bought. Nothing was changed.")) } else { f })?;
    Ok((key, name))
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan(x: &Ctx, args: &Value, lang: &str) -> Out<(&'static Act, Plan)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    let say = |key: &str, vars: &[(&str, String)]| x.e.texts.t(lang, key, vars);
    let plan = match act.name {
        "add" => add(x, args)?,
        "update" => update(x, args)?,
        "buy" => buy(x, args)?,
        "unbuy" => unbuy(x, args)?,
        "remove" => {
            let ids = ids(&args["ids"], MOST)?;
            let found = ids.iter().map(|id| to_buy(x, *id)).collect::<Out<Vec<Item>>>()?;
            let which = first(&found, |n| say("card.more", &[("n", n.to_string())]));
            Plan {
                title: say("card.remove", &[]),
                rows: vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), which)],
                stamp: stamp(&found.iter().map(|i| (i.id, i.rev, i.said())).collect::<Vec<_>>()),
                work: Box::new(move |ch| {
                    let gone = list::remove(ch, &ids)?;
                    done(format!("{} removed: {}.", gone.len(), names(&gone)), json!({ "removed": ids }))
                }),
            }
        }
        "refill" => {
            let how = args["how"].as_str().and_then(|h| ["later", "never", "on"].into_iter().find(|o| *o == h));
            let how = how.ok_or_else(|| tell("`how` must be `later`, `never` or `on`"))?;
            let (key, name) = known(x, args)?;
            just(move |ch| {
                due::refill(ch, &key, how)?;
                let until = ch.x.thing(&key)?.and_then(|t| t.rest_until);
                let said = match how {
                    "later" => format!("{name}: not suggested before {}.", until.as_deref().unwrap_or("then")),
                    "never" => format!("{name}: no longer suggested."),
                    _ => format!("{name}: suggested again when it is time."),
                };
                done(said, json!({ "name": name, "how": how, "until": until }))
            })
        }
        "hide_bought" => just(|ch| {
            let n = list::hide_bought(ch)?;
            done(format!("{n} hidden. The records stay."), json!({ "n": n }))
        }),
        "forget" => {
            let (key, name) = known(x, args)?;
            let past = x.bought_of(&key)?;
            if past.is_empty() {
                return Err(tell(format!("{name} has no record of being bought. Nothing was changed.")));
            }
            Plan {
                title: say("card.forget", &[]),
                rows: vec![(say("card.name", &[]), name), (say("card.times", &[]), past.len().to_string())],
                stamp: stamp(&(&key, past.iter().map(|i| (i.id, i.said())).collect::<Vec<_>>())),
                work: Box::new(move |ch| {
                    let (n, name) = list::forget(ch.x, &key)?;
                    done(format!("{n} records of {name} deleted."), json!({ "n": n, "name": name }))
                }),
            }
        }
        "aisles" => match one_of(args, &["add", "rename", "order"])? {
            "add" => {
                let name = need(&args["add"], "`add`", aisles::NAME_MAX)?;
                just(move |ch| {
                    let made = aisles::add(ch.x, &name)?;
                    done(format!("Aisle {name} added."), made)
                })
            }
            "rename" => {
                let id = aisle(&args["rename"]["id"], "`rename.id`", &aisles::all(x)?)?.ok_or_else(|| tell("`rename.id` is missing"))?;
                let name = need(&args["rename"]["name"], "`rename.name`", aisles::NAME_MAX)?;
                just(move |ch| {
                    aisles::rename(ch.x, &id, &name)?;
                    done(format!("Aisle renamed to {name}."), json!({ "id": id, "name": name }))
                })
            }
            _ => {
                let order = args["order"].clone();
                just(move |ch| {
                    aisles::reorder(ch.x, &order)?;
                    let now = aisles::all(ch.x)?;
                    done("The order of the aisles is saved.", json!({ "aisles": now.iter().map(|a| json!({ "id": a.id, "name": a.name })).collect::<Vec<_>>() }))
                })
            }
        },
        "delete_aisle" if one_of(args, &["aisle", "reset"])? == "reset" => {
            if args["reset"] != true {
                return Err(tell("`reset` must be true"));
            }
            let all = aisles::all(x)?;
            let gone: Vec<&str> = all.iter().filter(|a| a.named && aisles::is_first(&a.id)).map(|a| a.name.as_str()).collect();
            let gone = if gone.is_empty() { say("card.no_names", &[]) } else { gone.join(", ") };
            Plan {
                title: say("card.reset_aisles", &[]),
                rows: vec![(say("card.gone_names", &[]), gone)],
                stamp: stamp(&all),
                work: Box::new(|ch| {
                    aisles::reset(ch.x)?;
                    done(format!("The {} first aisles are back.", AISLES.len()), json!({ "reset": true }))
                }),
            }
        }
        "delete_aisle" => {
            let all = aisles::all(x)?;
            let id = aisle(&args["aisle"], "`aisle`", &all)?.unwrap_or_default();
            if id == OTHER {
                return Err(user("error.aisle_fixed"));
            }
            let name = all.into_iter().find(|a| a.id == id).map(|a| a.name).unwrap_or_default();
            let here: Vec<i64> = list::sorted(x)?.iter().filter(|i| i.aisle == id).map(|i| i.id).collect();
            Plan {
                title: say("card.delete_aisle", &[]),
                rows: vec![(say("card.name", &[]), name.clone()), (say("card.moving", &[]), here.len().to_string())],
                stamp: stamp(&(&id, &name, here)),
                work: Box::new(move |ch| {
                    let out = aisles::delete(ch.x, &id)?;
                    done(format!("Aisle {name} deleted, {} things moved.", out["n"]), out)
                }),
            }
        }
        "load_sample" => just(|ch| {
            let out = sample::load(ch.x)?;
            done("Sample added. Everything in it is made up.", out)
        }),
        _ => {
            let made_up = sample::rows(x)?;
            if made_up.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            Plan {
                title: say("card.clear_sample", &[]),
                rows: vec![(say("card.count", &[]), made_up.len().to_string())],
                stamp: stamp(&made_up),
                work: Box::new(|ch| {
                    let out = sample::clear(ch.x)?;
                    done(format!("{} made-up rows removed.", out["n"]), out)
                }),
            }
        }
    };
    Ok((act, plan))
}

/// A row without what only the screen needs.
fn shown(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("key");
        o.remove("rev");
    }
    v
}

fn view(x: &Ctx, args: &Value) -> Rpc {
    let state = list::state(x)?;
    let mut out = json!({});
    for k in ["today", "aisles", "to_buy", "due", "bought", "never", "copy", "sample"] {
        out[k] = match &state[k] {
            Value::Array(rows) => rows.iter().cloned().map(shown).collect(),
            v => v.clone(),
        };
    }
    let n = |k: &str| state[k].as_array().map_or(0, Vec::len);
    let mut said = format!("{} to buy, {} due to buy again, {} bought lately.", n("to_buy"), n("due"), n("bought"));
    if state["sample"] != 0 {
        said += " Some of it is a made-up sample.";
    }
    if let Some(name) = text(&args["name"], "`name`", NAME_MAX)?.filter(|n| !n.is_empty()) {
        let key = x.key(&name);
        let known = x.thing(&key)?;
        let past = due::history(x, Some(&key))?.remove(&key);
        let days: Vec<String> = past.iter().flat_map(|b| b.days.iter().rev()).map(|d| day::write(*d)).collect();
        let name = due::name(x, &key).unwrap_or(name);
        said += &format!(" {name}: bought on {} days.", days.len());
        out["thing"] = json!({ "name": name, "on_list": !x.listed_of(&key)?.is_empty(), "days": days, "gap": past.as_ref().and_then(|b| b.gap),
            "last_qty": past.map(|b| b.qty), "never": known.as_ref().is_some_and(|t| t.never), "resting_until": known.and_then(|t| t.rest_until) });
    }
    done(said, out)
}

fn run(ch: &mut Change, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (act, plan) = plan(ch.x, args, &ch.x.e.lang)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some_and(|g| !g.is_null()) {
            "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    (plan.work)(ch)
}

fn bought(x: &Ctx, args: &Value) -> Rpc {
    let found = list::bought_in(x, &s(args, "month")).map_err(|f| if f.1 == "error.failed" { tell("`month` must be YYYY-MM") } else { f })?;
    done(format!("{} things bought in {}.", found["rows"].as_array().map_or(0, Vec::len), s(&found, "month")), found)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let out = match name {
        VIEW => app.read(|x| view(x, args)),
        BOUGHT => app.read(|x| bought(x, args)),
        EDIT => app.change(|ch| run(ch, args, stamp, outside)),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    out.map_err(plain)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let card = app.read(|x| {
        let (_, plan) = plan(x, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    });
    card.map_err(plain)
}
