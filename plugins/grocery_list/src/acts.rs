//! What each action of a tool that changes something does. The card and the work are one plan, made again when it runs: when what it
//! would touch is no longer what the card showed, nothing happens.
use crate::aisles::{self, Aisle};
use crate::answers::shown;
use crate::goods::{AISLES as FIRST_AISLES, OTHER};
use crate::list::{self, By, Edited, New, Patch, Tally};
use crate::rpc::{Out, Rpc, user};
use crate::store::{self, Change, Ctx, DISH_MAX, Item, NAME_MAX, NOTE_MAX, QTY_MAX, clean, letters};
use crate::tools::{AISLE, EDIT, PURCHASE, PURCHASES, SUGGESTION, VIEW, tell};
use crate::{amount, due, sample};
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Things named on a card.
const NAMED: usize = 5;

type Work = Box<dyn FnOnce(&mut Change) -> Rpc>;

pub struct Plan {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work,
}

fn just(work: impl FnOnce(&mut Change) -> Rpc + 'static) -> Plan {
    Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Box::new(work) }
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action would do now. The card is in `lang`, the language the person reads. `args` fit the schema of the tool.
pub fn plan(x: &Ctx, tool: &str, act: &str, args: &Value, lang: &str) -> Out<Plan> {
    let say = |key: &str, vars: &[(&str, String)]| x.e.texts.t(lang, key, vars);
    match (tool, act) {
        (EDIT, "add") => add(x, args),
        (EDIT, "update") => update(x, args),
        (EDIT, "move") => move_to(x, args),
        (EDIT, "buy") => buy(x, args),
        (EDIT, _) => remove(x, args, say),
        (PURCHASE, "unbuy") => unbuy(x, args),
        (PURCHASE, "hide") => Ok(just(|ch| {
            let n = list::hide_bought(ch)?;
            done(format!("{n} hidden. The records stay."), json!({ "n": n }))
        })),
        (PURCHASE, _) => forget(x, args, say),
        (SUGGESTION, _) => suggest(x, act, args),
        (AISLE, "add") => {
            let name = need(&args["name"], "name", aisles::NAME_MAX)?;
            Ok(just(move |ch| {
                let made = aisles::add(ch.x, &name)?;
                done(format!("Aisle {name} added."), made)
            }))
        }
        (AISLE, "rename") => {
            let id = aisle(&args["aisle"], "aisle", &aisles::all(x)?)?.unwrap_or_default();
            let name = need(&args["name"], "name", aisles::NAME_MAX)?;
            Ok(just(move |ch| {
                aisles::rename(ch.x, &id, &name)?;
                done(format!("Aisle renamed to {name}."), json!({ "id": id, "name": name }))
            }))
        }
        (AISLE, "order") => {
            let order = args["aisles"].clone();
            Ok(just(move |ch| {
                aisles::reorder(ch.x, &order)?;
                let now = aisles::all(ch.x)?;
                done("The order of the aisles is saved.", json!({ "aisles": now.iter().map(|a| json!({ "id": a.id, "name": a.name })).collect::<Vec<_>>() }))
            }))
        }
        (AISLE, "delete") => delete_aisle(x, args, say),
        (AISLE, _) => reset_aisles(x, say),
        (_, "load") => Ok(just(|ch| {
            let out = sample::load(ch.x)?;
            done("Sample added. Everything in it is made up.", out)
        })),
        _ => {
            let made_up = sample::rows(x)?;
            if made_up.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            Ok(Plan {
                title: say("card.clear_sample", &[]),
                rows: vec![(say("card.count", &[]), made_up.len().to_string())],
                stamp: stamp(&made_up),
                work: Box::new(|ch| {
                    let out = sample::clear(ch.x)?;
                    done(format!("{} made-up rows removed.", out["n"]), out)
                }),
            })
        }
    }
}

/// A text of at most `max` letters, or None when it was not given.
pub fn text(v: &Value, at: &str, max: usize) -> Out<Option<String>> {
    let Some(s) = v.as_str().map(|s| clean(s, usize::MAX)) else { return Ok(None) };
    if letters(&s) > max {
        return Err(tell(format!("`{at}` is {} letters long; at most {max} are kept", letters(&s))));
    }
    Ok(Some(s))
}

fn need(v: &Value, at: &str, max: usize) -> Out<String> {
    text(v, at, max)?.filter(|s| !s.is_empty()).ok_or_else(|| tell(format!("`{at}` must be a text of 1 to {max} letters")))
}

fn quantity(v: &Value, at: &str) -> Out<Option<String>> {
    let qty = text(v, at, QTY_MAX)?;
    if qty.as_ref().is_some_and(|q| amount::is_zero(q)) {
        return Err(tell(format!("`{at}` must be more than 0. Leave it out when the quantity is unknown")));
    }
    Ok(qty)
}

fn marked(v: &Value) -> Option<String> {
    v.as_str().and_then(store::mark).map(String::from)
}

fn aisle(v: &Value, at: &str, all: &[Aisle]) -> Out<Option<String>> {
    let Some(id) = v.as_str() else { return Ok(None) };
    let names = || all.iter().map(|a| format!("{} ({})", a.id, a.name)).collect::<Vec<_>>().join(", ");
    all.iter().find(|a| a.id == id).map(|a| Some(a.id.clone())).ok_or_else(|| tell(format!("`{at}` must be the id of an aisle: {}", names())))
}

fn rows(v: &Value) -> impl Iterator<Item = (usize, &Value)> {
    v.as_array().into_iter().flatten().enumerate()
}

fn to_buy(x: &Ctx, id: i64) -> Out<Item> {
    match x.item(id)? {
        Some(i) if i.on.is_none() => Ok(i),
        Some(i) => Err(tell(format!("{id} ({}) is bought already. Nothing was changed.", i.name))),
        None => Err(tell(format!("Nothing to buy has the id {id}. Nothing was changed. Read `to_buy` from {VIEW}."))),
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
    for (n, r) in rows(&args["items"]) {
        let at = |k: &str| format!("items[{n}].{k}");
        news.push(New {
            name: need(&r["name"], &at("name"), NAME_MAX)?,
            key: None,
            qty: quantity(&r["qty"], &at("qty"))?.unwrap_or_default(),
            note: text(&r["note"], &at("note"), NOTE_MAX)?.unwrap_or_default(),
            mark: marked(&r["mark"]).unwrap_or_default(),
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

fn move_to(x: &Ctx, args: &Value) -> Out<Plan> {
    let all = aisles::all(x)?;
    let mut moves = vec![];
    for (n, m) in rows(&args["moves"]) {
        let to = aisle(&m["aisle"], &format!("moves[{n}].aisle"), &all)?.unwrap_or_default();
        moves.push((to_buy(x, m["id"].as_i64().unwrap_or(0))?.id, to));
    }
    Ok(just(move |ch| {
        for (id, to) in &moves {
            list::edit(ch, *id, None, &Patch { aisle: Some(to.clone()), ..Patch::default() }, false, By::Told)?;
        }
        done(format!("{} moved.", moves.len()), json!({ "moved": moves.iter().map(|(id, to)| json!({ "id": id, "aisle": to })).collect::<Vec<_>>() }))
    }))
}

fn update(x: &Ctx, args: &Value) -> Out<Plan> {
    let id = to_buy(x, args["id"].as_i64().unwrap_or(0))?.id;
    let set = &args["set"];
    if set.as_object().is_none_or(|o| o.is_empty()) {
        return Err(tell("`set` must hold at least one of `name`, `qty`, `note`, `mark`, `aisle`"));
    }
    let patch = Patch {
        name: if set["name"].is_null() { None } else { Some(need(&set["name"], "set.name", NAME_MAX)?) },
        qty: quantity(&set["qty"], "set.qty")?,
        note: text(&set["note"], "set.note", NOTE_MAX)?,
        mark: marked(&set["mark"]),
        aisle: aisle(&set["aisle"], "set.aisle", &aisles::all(x)?)?,
    };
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
        Edited::Bad { qty: Some(key), .. } => Err(user(key)),
        _ => Err(user("error.gone")),
    }))
}

fn buy(x: &Ctx, args: &Value) -> Out<Plan> {
    let given: Vec<&str> = ["ids", "all", "items"].into_iter().filter(|k| !args[*k].is_null()).collect();
    let ids = match given[..] {
        ["items"] => return buy_named(args),
        ["all"] if args["all"] == true => list::sorted(x)?.into_iter().map(|i| i.id).collect(),
        ["all"] => return Err(tell("`all` must be true")),
        ["ids"] => list::ids(&args["ids"]),
        _ => return Err(tell("Give exactly one of `ids`, `all`, `items`")),
    };
    for id in &ids {
        if x.item(*id)?.is_none() {
            return Err(tell(format!("Nothing has the id {id}. Nothing was changed. Read `to_buy` from {VIEW}.")));
        }
    }
    Ok(just(move |ch| {
        let got = list::buy(ch, &ids)?;
        let past = ids.len() - got.len();
        let also = if past > 0 { format!(" {past} had been bought already.") } else { String::new() };
        done(format!("{} bought: {}.{also}", got.len(), names(&got)), json!({ "bought": got.iter().map(|i| i.id).collect::<Vec<_>>(), "already": past }))
    }))
}

fn buy_named(args: &Value) -> Out<Plan> {
    let mut named = vec![];
    for (n, r) in rows(&args["items"]) {
        if let Some(k) = r.as_object().into_iter().flat_map(|o| o.keys()).find(|k| !["name", "qty"].contains(&k.as_str())) {
            return Err(tell(format!("`buy` does not take `items[{n}].{k}`. It takes: name, qty")));
        }
        named.push((need(&r["name"], &format!("items[{n}].name"), NAME_MAX)?, quantity(&r["qty"], &format!("items[{n}].qty"))?.unwrap_or_default()));
    }
    Ok(just(move |ch| {
        let (mut from_list, mut recorded) = (vec![], vec![]);
        for (name, qty) in named {
            if list::buy_named(ch, &name, &qty)? { from_list.push(name) } else { recorded.push(name) }
        }
        let said = format!("{} on the list marked as bought, {} not on the list recorded as bought today.", from_list.len(), recorded.len());
        done(said, json!({ "bought": from_list, "recorded": recorded }))
    }))
}

fn remove(x: &Ctx, args: &Value, say: impl Fn(&str, &[(&str, String)]) -> String) -> Out<Plan> {
    let ids = list::ids(&args["ids"]);
    let found = ids.iter().map(|id| to_buy(x, *id)).collect::<Out<Vec<Item>>>()?;
    let which = first(&found, |n| say("card.more", &[("n", n.to_string())]));
    Ok(Plan {
        title: say("card.remove", &[]),
        rows: vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), which)],
        stamp: stamp(&found.iter().map(|i| (i.id, i.rev, i.said())).collect::<Vec<_>>()),
        work: Box::new(move |ch| {
            let gone = list::remove(ch, &ids)?;
            done(format!("{} removed: {}.", gone.len(), names(&gone)), json!({ "removed": ids }))
        }),
    })
}

fn unbuy(x: &Ctx, args: &Value) -> Out<Plan> {
    let ids = list::ids(&args["ids"]);
    for id in &ids {
        match x.item(*id)? {
            Some(i) if i.on.is_some() => {}
            Some(i) => return Err(tell(format!("{id} ({}) is on the list already. Nothing was changed.", i.name))),
            None => return Err(tell(format!("Nothing bought has the id {id}. Nothing was changed. Read `bought` from {PURCHASES}."))),
        }
    }
    Ok(just(move |ch| {
        let back = ids.iter().map(|id| list::unbuy(ch, *id)).collect::<Out<Vec<_>>>()?;
        done(format!("{} back on the list: {}.", back.len(), back.join(", ")), json!({ "names": back }))
    }))
}

/// A thing the person has had on the list, by any of its names.
fn known(x: &Ctx, args: &Value) -> Out<(String, String)> {
    let name = need(&args["name"], "name", NAME_MAX)?;
    let key = x.key(&name);
    let name = due::name(x, &key).map_err(|f| if f.1 == "error.gone" { tell(format!("\"{name}\" was never on the list or bought. Nothing was changed.")) } else { f })?;
    Ok((key, name))
}

fn forget(x: &Ctx, args: &Value, say: impl Fn(&str, &[(&str, String)]) -> String) -> Out<Plan> {
    let (key, name) = known(x, args)?;
    let past = x.bought_of(&key)?;
    if past.is_empty() {
        return Err(tell(format!("{name} has no record of being bought. Nothing was changed.")));
    }
    Ok(Plan {
        title: say("card.forget", &[]),
        rows: vec![(say("card.name", &[]), name), (say("card.times", &[]), past.len().to_string())],
        stamp: stamp(&(&key, past.iter().map(|i| (i.id, i.said())).collect::<Vec<_>>())),
        work: Box::new(move |ch| {
            let (n, name) = list::forget(ch.x, &key)?;
            done(format!("{n} records of {name} deleted."), json!({ "n": n, "name": name }))
        }),
    })
}

fn suggest(x: &Ctx, act: &str, args: &Value) -> Out<Plan> {
    let (key, name) = known(x, args)?;
    let how = match act {
        "later" => "later",
        "never" => "never",
        _ => "on",
    };
    Ok(just(move |ch| {
        due::refill(ch, &key, how)?;
        let until = ch.x.thing(&key)?.and_then(|t| t.rest_until);
        let said = match how {
            "later" => format!("{name}: not suggested before {}.", until.as_deref().unwrap_or("then")),
            "never" => format!("{name}: no longer suggested."),
            _ => format!("{name}: suggested again when it is time."),
        };
        done(said, json!({ "name": name, "until": until }))
    }))
}

fn delete_aisle(x: &Ctx, args: &Value, say: impl Fn(&str, &[(&str, String)]) -> String) -> Out<Plan> {
    let all = aisles::all(x)?;
    let id = aisle(&args["aisle"], "aisle", &all)?.unwrap_or_default();
    if id == OTHER {
        return Err(user("error.aisle_fixed"));
    }
    let name = all.into_iter().find(|a| a.id == id).map(|a| a.name).unwrap_or_default();
    let here: Vec<i64> = list::sorted(x)?.iter().filter(|i| i.aisle == id).map(|i| i.id).collect();
    Ok(Plan {
        title: say("card.delete_aisle", &[]),
        rows: vec![(say("card.name", &[]), name.clone()), (say("card.moving", &[]), here.len().to_string())],
        stamp: stamp(&(&id, &name, here)),
        work: Box::new(move |ch| {
            let out = aisles::delete(ch.x, &id)?;
            done(format!("Aisle {name} deleted, {} things moved.", out["n"]), out)
        }),
    })
}

fn reset_aisles(x: &Ctx, say: impl Fn(&str, &[(&str, String)]) -> String) -> Out<Plan> {
    let all = aisles::all(x)?;
    let gone: Vec<&str> = all.iter().filter(|a| a.named && aisles::is_first(&a.id)).map(|a| a.name.as_str()).collect();
    let gone = if gone.is_empty() { say("card.no_names", &[]) } else { gone.join(", ") };
    Ok(Plan {
        title: say("card.reset_aisles", &[]),
        rows: vec![(say("card.gone_names", &[]), gone)],
        stamp: stamp(&all),
        work: Box::new(|ch| {
            aisles::reset(ch.x)?;
            done(format!("The {} first aisles are back.", FIRST_AISLES.len()), json!({ "reset": true }))
        }),
    })
}
