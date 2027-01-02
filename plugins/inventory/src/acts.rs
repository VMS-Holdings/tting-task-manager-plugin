//! The actions behind the assistant's tools. They call what the screen calls and put the answer in plain English.
use crate::app::{App, Cx, refused};
use crate::items::{Shelf, Which, status};
use crate::rpc::{Fault, Out, Rpc, ids, s, strings, yes};
use crate::shape::tell;
use crate::tools as t;
use crate::{attrs, clock, db, drafts, export, files, history, items, num, partners, safety, sample, share, summary, txs};
use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Things named on a card.
const NAMED: usize = 5;
/// Rows in one answer.
pub const MOST: usize = 200;

#[derive(Default)]
pub struct Done {
    pub said: String,
    pub result: Value,
    /// `{ file, name }` of an exported file.
    pub file: Option<Value>,
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// What the work touches, in no language: when it changes, the card is no longer true.
    touches: Vec<String>,
}

impl Done {
    fn new(said: impl Into<String>, result: Value) -> Done {
        Done { said: said.into(), result, ..Done::default() }
    }

    pub fn stamp(&self) -> String {
        let mut h = DefaultHasher::new();
        self.touches.hash(&mut h);
        format!("{:x}", h.finish())
    }

    fn card(mut self, title: String, rows: Vec<(String, String)>, touches: Vec<String>) -> Done {
        (self.title, self.rows, self.touches) = (title, rows, touches);
        self
    }
}

// ---------- reading arguments ----------

/// Items by id or SKU, live ones only.
fn item_ids(cx: &Cx, list: &Value) -> Out<Vec<i64>> {
    let mut out = vec![];
    for v in list.as_array().into_iter().flatten() {
        let id = item_id(cx, v)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn item_id(cx: &Cx, v: &Value) -> Out<i64> {
    let find = |sql: &str, p: &dyn rusqlite::ToSql| db::one(cx.c, sql, [p], |r| r.get::<_, i64>(0));
    let found = match (v.as_i64(), v.as_str()) {
        (Some(id), _) => find("SELECT id FROM items WHERE deleted_at IS NULL AND id = ?1", &id)?,
        (_, Some(sku)) => match find("SELECT id FROM items WHERE deleted_at IS NULL AND lower(sku) = lower(?1)", &sku.trim())? {
            None => find("SELECT id FROM items WHERE deleted_at IS NULL AND CAST(id AS TEXT) = ?1", &sku.trim())?,
            found => found,
        },
        _ => None,
    };
    found.ok_or_else(|| tell(format!("No item {v}. Nothing was done. Find its id with inventory_find.")))
}

fn day_of(args: &Value, key: &str) -> Out<Option<NaiveDate>> {
    let text = s(args, key);
    if text.is_empty() {
        return Ok(None);
    }
    text.parse().map(Some).map_err(|_| tell(format!("`{key}` must be a day like 2026-12-31")))
}

/// Both days are counted.
fn span(args: &Value) -> Out<(Option<i64>, Option<i64>)> {
    let to = day_of(args, "to")?.and_then(|d| d.succ_opt());
    Ok((day_of(args, "from")?.map(clock::start), to.map(clock::start)))
}

fn moment(cx: &Cx, args: &Value) -> Out<Option<i64>> {
    let text = s(args, "at").replace('T', " ");
    if text.is_empty() {
        return Ok(None);
    }
    let at = if let Ok(t) = NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M").or_else(|_| NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S")) {
        clock::moment(t)
    } else {
        let day: NaiveDate = text.parse().map_err(|_| tell("`at` must be like 2026-12-31 or 2026-12-31 14:30"))?;
        if day == clock::day(cx.now) { cx.now } else { clock::at(day, 12, 0) }
    };
    if at > cx.now { Err(tell("`at` is in the future. Nothing was done.")) } else { Ok(Some(at)) }
}

fn partner_id(cx: &Cx, v: &Value, kind: &str) -> Out<Option<i64>> {
    if v.is_null() || v == "" {
        return Ok(None);
    }
    let side = partners::side(kind).ok_or_else(|| tell("An adjustment has no partner."))?;
    let found = match (v.as_i64(), v.as_str()) {
        (Some(id), _) => partners::get(cx.c, id)?.filter(|p| p["deleted_at"].is_null() && p["kind"] == side).map(|_| id),
        (_, Some(name)) => partners::named(cx.c, side, name)?,
        _ => None,
    };
    found.map(Some).ok_or_else(|| tell(format!("No {side} {v}. Nothing was done. See inventory_partners, or add one with inventory_edit_partners.")))
}

fn lines(cx: &Cx, args: &Value, kind: &str, may_be_empty: bool) -> Out<Vec<Value>> {
    let rows = args["lines"].as_array().cloned().unwrap_or_default();
    if rows.len() > 200 || (rows.is_empty() && !may_be_empty) {
        return Err(tell("`lines` must hold 1 to 200 lines"));
    }
    let mut out = vec![];
    for r in &rows {
        let item = item_id(cx, &r["item"])?;
        if !(may_be_empty && r["quantity"].is_null()) {
            txs::good_qty(kind, &r["quantity"]).map_err(|_| tell(format!("The quantity {} of item {} cannot be used: it must be {}, with 4 decimals at most.", r["quantity"], r["item"], if kind == "adjust" { "0 or more" } else { "more than 0" })))?;
        }
        out.push(json!({ "item": item, "qty": r["quantity"] }));
    }
    Ok(out)
}

fn values(cx: &Cx, given: &Value) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for (name, v) in given.as_object().into_iter().flatten() {
        let a = attrs::find(cx.c, name)?.ok_or_else(|| tell(format!("No attribute \"{name}\". Nothing was done. Add it with inventory_edit_attributes.")))?;
        if a.kind == "file" && v != "" {
            return Err(tell(format!("\"{name}\" holds a file, which only the person can add on the screen. An empty text takes it off.")));
        }
        out.insert(a.id.to_string(), v.clone());
    }
    Ok(out)
}

fn fields(cx: &Cx, given: &Value) -> Out<Value> {
    let mut out: Map<String, Value> = ["name", "sku", "barcode", "buy", "sell", "safety", "initial"].iter().filter_map(|k| Some((k.to_string(), given.get(*k)?.clone()))).collect();
    if given.get("attributes").is_some() {
        out.insert("values".into(), Value::Object(values(cx, &given["attributes"])?));
    }
    if yes(given, "remove_photo") {
        out.insert("photo".into(), json!(""));
    }
    Ok(Value::Object(out))
}

/// What the screen would show as a window, as an error in English. Nothing was saved.
fn accept(cx: &Cx, answer: Value) -> Rpc {
    if !refused(&answer) {
        return Ok(answer);
    }
    let text = |k: &Value| cx.env.texts.t("en", k.as_str().unwrap_or_default(), &[]);
    let names = |k: &str| answer[k].as_array().into_iter().flatten().map(|i| i["name"].as_str().or(i.as_str()).unwrap_or_default().to_string()).collect::<Vec<_>>().join(", ");
    let why = if let Some(e) = answer["errors"].as_object() {
        e.iter().map(|(k, v)| format!("{k}: {}", text(v))).collect::<Vec<_>>().join("; ")
    } else if let Some(e) = answer["errors"].as_array() {
        e.iter().take(10).map(|e| format!("item {}, {}: {}", e["row"].as_u64().unwrap_or(0) + 1, s(e, "field"), text(&e["key"]))).collect::<Vec<_>>().join("; ")
    } else if answer["dup"].is_array() {
        format!("These items have the same barcode: {}. Ask the user, then set `same_barcode_ok`", names("dup"))
    } else if answer["dup"] == true {
        "A partner has this name already. Ask the user, then set `same_name_ok`".into()
    } else if answer["ask"] == "over" {
        let list = answer["items"].as_array().into_iter().flatten().map(|i| format!("{} (there are {})", s(i, "name"), i["have"])).collect::<Vec<_>>().join(", ");
        format!("More would go out than there is: {list}. If the user wants this, use the action ending in `_over`, which shows them a card")
    } else if answer["ask"] == "moved" {
        format!("The stock changed since the draft was written: {}. Save the draft again with the counted stock", names("items"))
    } else if let Some(b) = answer["blocked"].as_array() {
        b.iter().map(|b| format!("draft {} cannot be finished: {}", b["draft"], match b["why"].as_str() { Some("empty") => "it has no items", Some("no_qty") => "a quantity is missing", _ => "an item was deleted" })).collect::<Vec<_>>().join("; ")
    } else if answer["blocked"].is_string() {
        format!("These items were deleted: {}", names("items"))
    } else {
        "It was deleted or changed meanwhile".into()
    };
    Err(tell(format!("{why}. Nothing was done.")))
}

/// Errors of the shared functions are keys of the texts.
fn english(cx: &Cx, f: Fault) -> Fault {
    if f.1.starts_with("error.") || f.1.starts_with("bad.") { tell(format!("{} Nothing was done.", cx.env.texts.t("en", &f.1, &[]))) } else { f }
}

// ---------- cards ----------

fn few(cx: &Cx, all: &[String]) -> String {
    let mut out: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        out.push(cx.say("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    if out.is_empty() { cx.say("card.none", &[]) } else { out.join("\n") }
}

/// Names for a card, with what tells an item from others: its values, and its SKU when it has none or another item has the same.
fn labels(cx: &Cx, list: &[&items::Item]) -> Out<HashMap<i64, String>> {
    let shelf = Shelf::load(cx, Which::Live)?;
    let (mut seen, mut twins) = (HashSet::new(), HashMap::new());
    for i in shelf.items.iter().chain(list.iter().copied()).filter(|i| seen.insert(i.id)) {
        *twins.entry((i.name.clone(), shelf.line(i))).or_insert(0) += 1;
    }
    let label = |i: &items::Item| {
        let line = shelf.line(i);
        let alone = twins.get(&(i.name.clone(), line.clone())) == Some(&1);
        let more: Vec<&str> = [line.as_str(), if alone && !line.is_empty() { "" } else { &i.sku }].into_iter().filter(|x| !x.is_empty()).collect();
        format!("{} ({})", i.name, more.join(", "))
    };
    Ok(list.iter().map(|i| (i.id, label(i))).collect())
}

/// Stock of every item of `ids`, to compare before and after.
fn stocks(cx: &Cx, ids: &[i64]) -> Out<Vec<(i64, String, i64)>> {
    Ok(Shelf::load(cx, Which::Ids(ids))?.items.into_iter().map(|i| (i.id, i.name, i.stock)).collect())
}

type Stocks = Vec<(i64, String, i64)>;

/// `Soap 12 → 36` for each item whose stock changes, and the same without words for the stamp.
fn moved(cx: &Cx, before: &Stocks) -> Out<(Vec<String>, Vec<String>)> {
    let after = stocks(cx, &before.iter().map(|b| b.0).collect::<Vec<_>>())?;
    let pairs: Vec<_> = before.iter().zip(&after).filter(|(b, a)| b.2 != a.2).collect();
    let shelf = Shelf::load(cx, Which::Ids(&pairs.iter().map(|(b, _)| b.0).collect::<Vec<_>>()))?;
    let names = labels(cx, &shelf.items.iter().collect::<Vec<_>>())?;
    let show = |n: i64| num::show(n, num::QTY);
    Ok(pairs.iter().map(|(b, a)| (format!("{} {} → {}", names[&b.0], show(b.2), show(a.2)), format!("{}:{}:{}", b.0, b.2, a.2))).unzip())
}

fn record_line(cx: &Cx, t: &txs::Row) -> String {
    format!("{} {}", cx.say(&format!("kind.{}", t.kind), &[]), clock::stamp(t.at))
}

fn row(cx: &Cx, key: &str, value: impl Into<String>) -> (String, String) {
    (cx.say(&format!("card.{key}"), &[]), value.into())
}

// ---------- reading ----------

pub fn look(app: &App, cx: &Cx, tool: &str, action: &str, args: &Value) -> Out<Done> {
    let done = match tool {
        t::FIND => find(cx, args),
        t::LOW => {
            let groups = safety::groups(&Shelf::load(cx, Which::Live)?);
            let said = groups.iter().map(|(name, rows)| format!("{} {name}", rows.len())).collect::<Vec<_>>().join(", ");
            let mut all: Map<String, Value> = groups.into_iter().map(|(name, rows)| (name.to_string(), json!(rows))).collect();
            all.insert("alarm".into(), safety::alarm(cx.c)?);
            all.insert("sample".into(), json!(sample::there(cx)?));
            Ok(Done::new(format!("{said}."), Value::Object(all)))
        }
        t::HISTORY => past(cx, args),
        t::SUMMARY => {
            let (from, to) = span(args)?;
            let mut all = summary::make(cx, &json!({ "from": from, "to": to }))?;
            if !yes(args, "daily") {
                all.as_object_mut().map(|m| m.remove("days"));
            }
            let t = &all["total"];
            Ok(Done::new(format!("In {}, out {}, adjusted {}, {} at the end.", t["in"], t["out"], t["adjust"], t["end"]), all))
        }
        t::OWN_ITEMS => share::items(cx, args).map(|v| Done::new(format!("{} items.", v["total"]), v)),
        t::ON_DAY => share::stock(cx, args).map(|v| Done::new(format!("{} items at the end of {}.", v["items"].as_array().map_or(0, Vec::len), v["day"].as_str().unwrap_or_default()), v)),
        t::DRAFTS => {
            let list = drafts::list(cx, args)?;
            Ok(Done::new(format!("{} drafts.", list["drafts"].as_array().map_or(0, Vec::len)), list))
        }
        t::ATTRIBUTES => {
            let mut all = vec![];
            for a in attrs::list(cx.c)? {
                all.push(json!({ "id": a.id, "name": a.name, "kind": a.kind, "used": attrs::used(cx.c, a.id)? }));
            }
            Ok(Done::new(format!("{} attributes.", all.len()), json!({ "attributes": all })))
        }
        t::PARTNERS => {
            let (text, kind) = (s(args, "text").to_lowercase(), s(args, "partner_kind"));
            let mut all = partners::list(cx.c)?;
            all.retain(|p| {
                let hay = ["name", "phone", "email", "address", "memo"].map(|k| s(p, k)).join("\n").to_lowercase();
                p["deleted_at"].is_null() != yes(args, "deleted") && (kind.is_empty() || p["kind"] == kind.as_str()) && text.split_whitespace().all(|w| hay.contains(w))
            });
            Ok(Done::new(format!("{} partners.", all.len()), json!({ "partners": all })))
        }
        t::SUGGEST => {
            let only = item_ids(cx, &args["items"])?;
            let mut all = safety::suggest(app, cx, &json!({ "ai": true }))?;
            if let Some(rows) = all["rows"].as_array_mut() {
                rows.retain(|r| only.is_empty() || r["id"].as_i64().is_some_and(|id| only.contains(&id)));
                let names = Shelf::load(cx, Which::Live)?;
                rows.iter_mut().for_each(|r| r["name"] = json!(r["id"].as_i64().and_then(|id| names.find(id)).map(|i| &i.name)));
            }
            Ok(Done::new("Suggested safety stocks: `n`, a week of what went out on average. Nothing was saved. null means nothing to go by.", all))
        }
        _ => take_out(cx, action, args),
    };
    done.map_err(|e| english(cx, e))
}

/// One thing by its id, so what narrows a list has no meaning beside it.
fn alone(args: &Value, but: &str) -> Out<Option<i64>> {
    let Some(id) = args["id"].as_i64() else { return Ok(None) };
    match args.as_object().into_iter().flatten().find(|(k, _)| *k != "id" && *k != but) {
        Some((k, _)) => Err(tell(format!("`id` gives one alone. Leave out `{k}`, or leave out `id`"))),
        None => Ok(Some(id)),
    }
}

fn past(cx: &Cx, args: &Value) -> Out<Done> {
    if let Some(id) = alone(args, "version")? {
        let t = txs::view(cx, id, args["version"].as_i64())?;
        return Ok(Done::new(format!("Record {} with {} items.", t["id"], t["lines"].as_array().map_or(0, Vec::len)), t));
    }
    if args["version"].is_i64() {
        return Err(tell("`version` goes with the `id` of a record"));
    }
    let mut list = history::list(cx, &json!({ "filter": filter(cx, args)?, "sort": args["sort"], "limit": most(args), "offset": args["skip"] }))?;
    list.as_object_mut().map(|l| l.remove("has"));
    Ok(Done::new(format!("{} records, {} shown.", list["total"], list["rows"].as_array().map_or(0, Vec::len)), list))
}

fn most(args: &Value) -> usize {
    args["limit"].as_u64().map_or(50, |n| n as usize)
}

fn filter(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = span(args)?;
    // Deleted items have records too, so an id is taken as it is.
    let mut items = ids(args, "items");
    for sku in strings(args, "items") {
        items.push(item_id(cx, &json!(sku))?);
    }
    Ok(json!({ "from": from, "to": to, "items": items, "kinds": args["kinds"], "partners": args["partners"], "tags": args["tags"], "memo": args["memo_has"], "changed": args["changed"] }))
}

fn find(cx: &Cx, args: &Value) -> Out<Done> {
    if let Some(id) = alone(args, "")? {
        return whole(cx, id);
    }
    let shelf = Shelf::load(cx, if yes(args, "deleted") { Which::Deleted } else { Which::Live })?;
    let words: Vec<String> = s(args, "text").to_lowercase().split_whitespace().map(|w| if num::typed(w, false).is_some() { w.replace(',', "") } else { w.to_string() }).collect();
    let state = s(args, "status");
    let fits = |i: &&items::Item| {
        let price = |n: i64| num::show(n, num::PRICE);
        let mut hay = vec![i.name.clone(), i.sku.clone(), i.barcode.clone(), price(i.buy), price(i.sell)];
        hay.extend(shelf.attrs.iter().map(|a| shelf.value(i, a)));
        let hay = hay.join("\n").to_lowercase();
        words.iter().all(|w| hay.contains(w)) && (!yes(args, "in_stock") || i.stock > 0) && (state.is_empty() || status(i.stock, i.safety) == Some(state.as_str()))
    };
    let found: Vec<&items::Item> = shelf.items.iter().filter(fits).collect();
    if let [one] = found[..] {
        return whole(cx, one.id);
    }
    let brief = |i: &&items::Item| json!({ "id": i.id, "name": i.name, "sku": i.sku, "barcode": i.barcode, "stock": num::qty(i.stock), "safety": num::opt(i.safety), "status": status(i.stock, i.safety), "attributes": named(&shelf, i), "has_photo": !i.photo.is_empty(), "sample": i.sample });
    let shown: Vec<Value> = found.iter().skip(args["skip"].as_u64().unwrap_or(0) as usize).take(most(args)).map(brief).collect();
    Ok(Done::new(format!("{} items, {} shown.", found.len(), shown.len()), json!({ "total": found.len(), "items": shown })))
}

fn whole(cx: &Cx, id: i64) -> Out<Done> {
    let shelf = Shelf::load(cx, Which::Ids(&[id]))?;
    let one = shelf.find(id).ok_or_else(|| tell(format!("No item {id}. Find its id with inventory_find.")))?;
    let mut got = items::get(cx, &json!({ "id": id }))?;
    if let Some(moves) = got["moves"].as_array_mut() {
        let more = moves.len() > 20;
        moves.truncate(20);
        got["more"] = json!(more);
    }
    let mut log = items::log(cx, &json!({ "id": id }))?["log"].take();
    if let Some(l) = log.as_array_mut() {
        l.truncate(20);
    }
    got["log"] = log;
    got["item"]["attributes"] = named(&shelf, one);
    got["item"]["has_photo"] = json!(!one.photo.is_empty());
    Ok(Done::new(format!("{}: {} in stock.", one.name, num::show(one.stock, num::QTY)), got))
}

fn named(shelf: &Shelf, i: &items::Item) -> Value {
    Value::Object(shelf.attrs.iter().map(|a| (a.name.clone(), json!(shelf.value(i, a)))).filter(|(_, v)| v != "").collect())
}

fn take_out(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    let made = |file: Value| Done { file: Some(file.clone()), ..Done::new(format!("Made {}.", s(&file, "name")), json!({ "name": file["name"] })) };
    if action == "file" {
        return files::take_out(cx, args).map(made);
    }
    let (from, to) = span(args)?;
    let kind = if action == "partners" { &args["partner_kind"] } else { &args["kind"] };
    let mut ask = json!({ "what": action, "id": args["id"], "from": from, "to": to, "daily": yes(args, "daily"), "sort": args["sort"], "kind": kind });
    if action == "history" {
        ask["filter"] = filter(cx, args)?;
    }
    if action == "items" && args["items"].is_array() {
        ask["ids"] = json!(item_ids(cx, &args["items"])?);
    }
    export::make(cx, &ask).map(made)
}

// ---------- changing ----------

pub fn work(cx: &Cx, tool: &str, action: &str, args: &Value) -> Out<Done> {
    let done = match tool {
        t::RECORD if ["edit", "delete", "revert"].contains(&action) => fix(cx, action, args),
        t::RECORD => record(cx, action, args),
        t::EDIT_DRAFTS => draft(cx, action, args),
        t::EDIT_ITEMS => item(cx, action, args),
        t::EDIT_SAFETY => guard(cx, args),
        t::EDIT_ATTRIBUTES => attribute(cx, action, args),
        t::EDIT_PARTNERS => partner(cx, action, args),
        t::SETTINGS => alarm(cx, args),
        _ => example(cx, action),
    };
    done.map_err(|e| english(cx, e))
}

/// Ids that a change would pass over without a word.
fn all_there(what: &str, asked: &[i64], there: impl Fn(i64) -> Out<bool>) -> Out<()> {
    for id in asked {
        if !there(*id)? {
            return Err(tell(format!("No {what} {id}. Nothing was done.")));
        }
    }
    Ok(())
}

fn low_now(answer: &Value) -> String {
    let low: Vec<&str> = answer["newly_low"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if low.is_empty() { String::new() } else { format!(" Low now: {}.", low.join(", ")) }
}

fn record(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    let over = action == "out_over";
    let kind = if over { "out" } else { action };
    let sheet = json!({ "kind": kind, "at": moment(cx, args)?, "partner": partner_id(cx, &args["partner"], kind)?, "memo": s(args, "memo"), "files": [], "over_ok": over, "lines": lines(cx, args, kind, false)? });
    let touched: Vec<i64> = sheet["lines"].as_array().into_iter().flatten().filter_map(|l| l["item"].as_i64()).collect();
    let before = stocks(cx, &touched)?;
    let answer = accept(cx, txs::save(cx, &sheet)?)?;
    let (shown, touches) = moved(cx, &before)?;
    let said = format!("Recorded {} items.{}", answer["n"], low_now(&answer));
    Ok(Done::new(said, answer).card(cx.say("card.over", &[]), vec![row(cx, "stock", few(cx, &shown))], touches))
}

/// A count remembers the stock it was made against, so that finishing it later can tell when that has moved.
fn counted(cx: &Cx, kind: &str, mut list: Vec<Value>) -> Out<Vec<Value>> {
    if kind == "adjust" {
        let stock = stocks(cx, &list.iter().filter_map(|l| l["item"].as_i64()).collect::<Vec<_>>())?;
        list.iter_mut().for_each(|l| l["seen"] = json!(stock.iter().find(|x| l["item"] == x.0).map(|x| num::qty(x.2))));
    }
    Ok(list)
}

fn draft(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    if action == "save" {
        let old = match args["id"].as_i64() {
            Some(id) => Some(drafts::get(cx, id)?.ok_or_else(|| tell(format!("No draft {id}.")))?),
            None => None,
        };
        let kind = old.as_ref().map_or_else(|| s(args, "kind"), |d| d.kind.clone());
        if kind.is_empty() {
            return Err(tell("`save` needs `kind`: in, out or adjust"));
        }
        if args["kind"].is_string() && args["kind"] != kind.as_str() {
            return Err(tell(format!("Draft {} is of the kind {kind}, which cannot be changed. Nothing was done.", args["id"])));
        }
        let kept: Vec<Value> = old.iter().flat_map(|d| &d.lines).map(|l| json!({ "item": l["item"], "qty": num::opt(l["qty"].as_i64()), "seen": num::opt(l["seen"].as_i64()) })).collect();
        let sheet = json!({
            "id": args["id"], "kind": kind, "files": old.as_ref().map(|d| &d.files), "lines": if args["lines"].is_array() { counted(cx, &kind, lines(cx, args, &kind, true)?)? } else { kept },
            "at": if args["at"].is_null() { old.as_ref().and_then(|d| d.at) } else { moment(cx, args)? },
            "partner": if args.get("partner").is_none() { old.as_ref().and_then(|d| d.partner) } else { partner_id(cx, &args["partner"], &kind)? },
            "memo": if args["memo"].is_null() { old.as_ref().map(|d| d.memo.clone()).unwrap_or_default() } else { s(args, "memo") },
        });
        return Ok(Done::new("Saved the draft. The stock did not change.", accept(cx, drafts::save(cx, &sheet)?)?));
    }
    let asked = ids(args, "ids");
    let mut found = vec![];
    for id in &asked {
        found.push(drafts::get(cx, *id)?.ok_or_else(|| tell(format!("No draft {id}. Nothing was done.")))?);
    }
    let touches: Vec<String> = found.iter().map(|d| format!("draft {} {}", d.id, d.rev)).collect();
    if action == "delete" {
        let lines: Vec<String> = found.iter().map(|d| format!("{} {} {}", cx.say(&format!("kind.{}", d.kind), &[]), clock::stamp(d.created_at), d.memo.lines().next().unwrap_or_default()).trim().to_string()).collect();
        let answer = drafts::delete(cx, args)?;
        let rows = vec![row(cx, "count", found.len().to_string()), row(cx, "what", few(cx, &lines))];
        return Ok(Done::new(format!("{} drafts deleted.", answer["n"]), answer).card(cx.say("card.draft_delete", &[]), rows, touches));
    }
    let used: Vec<i64> = found.iter().flat_map(|d| d.lines.iter().filter_map(|l| l["item"].as_i64())).collect();
    let before = stocks(cx, &used)?;
    let answer = accept(cx, drafts::finish(cx, &json!({ "ids": asked, "over_ok": action == "finish_over" }))?)?;
    let (shown, stock) = moved(cx, &before)?;
    let said = format!("{} drafts finished.{}", answer["n"], low_now(&answer));
    let rows = vec![row(cx, "count", found.len().to_string()), row(cx, "stock", few(cx, &shown))];
    Ok(Done::new(said, answer).card(cx.say("card.draft_over", &[]), rows, [touches, stock].concat()))
}

fn fix(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    let id = args["id"].as_i64().unwrap_or_default();
    let old = txs::row(cx.c, id)?.filter(|t| t.deleted_at.is_none()).ok_or_else(|| tell(format!("No record {id}, or it was deleted.")))?;
    let mut touched: Vec<i64> = txs::deltas(cx.c, id)?.iter().map(|d| d.0).collect();
    let mut rows = vec![row(cx, "record", record_line(cx, &old))];
    let mut touches = vec![format!("tx {id} {}", old.version)];
    let new_lines = if action == "edit" && args["lines"].is_array() { Some(lines(cx, args, &old.kind, false)?) } else { None };
    touched.extend(new_lines.iter().flatten().filter_map(|l| l["item"].as_i64()));
    let before = stocks(cx, &touched)?;
    let (title, said, answer) = match action {
        "delete" => ("card.delete_tx", "The record was deleted and taken out of the stock.", txs::delete(cx, args)?),
        "revert" => {
            let version = args["version"].as_i64().unwrap_or_default();
            if version == old.version {
                return Err(tell("That is the version it has now."));
            }
            rows.push(row(cx, "what", cx.say("history.version", &[("n", version.to_string())])));
            ("card.revert", "The record is back to what it said then, as a new version.", txs::revert(cx, &json!({ "id": id, "version": version, "over_ok": true }))?)
        }
        _ => {
            let now = txs::view(cx, id, None)?;
            let kept = || now["lines"].as_array().into_iter().flatten().map(|l| json!({ "item": l["item"]["id"], "qty": l["qty"] })).collect();
            let had: Vec<i64> = now["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_i64()).collect();
            let files = if args["files"].is_array() { ids(args, "files") } else { had.clone() };
            all_there("file of this record", &files, |f| Ok(had.contains(&f)))?;
            let sheet = json!({
                "id": id, "over_ok": true, "files": files,
                "at": moment(cx, args)?, "partner": if args.get("partner").is_none() { old.partner } else { partner_id(cx, &args["partner"], &old.kind)? },
                "memo": if args["memo"].is_null() { old.memo.clone() } else { s(args, "memo") }, "lines": new_lines.unwrap_or_else(kept),
            });
            let answer = txs::save(cx, &sheet)?;
            rows.extend(changes(cx, &old, id, [&had, &files])?);
            ("card.edit", "The record was changed.", answer)
        }
    };
    let answer = accept(cx, answer)?;
    let (shown, stock) = moved(cx, &before)?;
    rows.push(row(cx, "stock", few(cx, &shown)));
    touches.extend(stock);
    Ok(Done::new(format!("{said}{}", low_now(&answer)), answer).card(cx.say(title, &[]), rows, touches))
}

/// Day, partner, note and files of an edited record, before and after.
fn changes(cx: &Cx, old: &txs::Row, id: i64, of: [&[i64]; 2]) -> Out<Option<(String, String)>> {
    let Some(new) = txs::row(cx.c, id)? else { return Ok(None) };
    let people = partners::references(cx.c)?;
    let none = cx.say("card.none", &[]);
    let who = |p: Option<i64>| p.and_then(|p| people.get(&p)).map_or_else(|| none.clone(), |p| s(p, "name"));
    let note = |m: &str| if m.is_empty() { none.clone() } else { crate::rpc::clip(m, 80) };
    let [had, has] = of.map(|f| files::listed(cx.c, f));
    let names = |f: Vec<Value>| if f.is_empty() { none.clone() } else { f.iter().map(|f| s(f, "name")).collect::<Vec<_>>().join(", ") };
    let pairs = [("files", names(had?), names(has?)), ("date", clock::stamp(old.at), clock::stamp(new.at)), ("partner", who(old.partner), who(new.partner)), ("memo", note(&old.memo), note(&new.memo))];
    let lines: Vec<String> = pairs.iter().filter(|(_, a, b)| a != b).map(|(k, a, b)| format!("{}: {a} → {b}", cx.say(&format!("field.{k}"), &[]))).collect();
    Ok((!lines.is_empty()).then(|| row(cx, "change", lines.join("\n"))))
}

fn item(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    match action {
        "add" => {
            let given = args["new_items"].as_array().cloned().unwrap_or_default();
            let rows = given.iter().map(|r| fields(cx, r)).collect::<Out<Vec<_>>>()?;
            if !yes(args, "same_barcode_ok") {
                for r in &rows {
                    let code = s(r, "barcode");
                    let same: Vec<String> = db::all(cx.c, "SELECT name FROM items WHERE deleted_at IS NULL AND barcode <> '' AND barcode = ?1", [&code], |r| r.get(0))?;
                    if !same.is_empty() {
                        return accept(cx, json!({ "dup": same })).map(|_| Done::default());
                    }
                }
            }
            added(cx, rows)
        }
        "add_options" => {
            let mut options = vec![];
            for o in args["options"].as_array().into_iter().flatten() {
                let name = s(o, "attribute");
                let a = attrs::find(cx.c, &name)?.filter(|a| a.kind == "text").ok_or_else(|| tell(format!("No text attribute \"{name}\". Nothing was done.")))?;
                options.push((a.id, strings(o, "values")));
            }
            let all = options.iter().map(|(_, v)| v.len().max(1)).try_fold(1usize, |a, b| a.checked_mul(b)).filter(|n| *n <= 10_000).map(|_| items::combine(&options));
            let all = all.filter(|a| a.len() <= 100).ok_or_else(|| tell("That makes more than 100 items. Nothing was done."))?;
            let base = fields(cx, args)?;
            let make = |values: &Vec<(i64, String)>| {
                let mut one = base.clone();
                for (a, v) in values {
                    one["values"][a.to_string()] = json!(v);
                }
                one
            };
            added(cx, all.iter().map(make).collect())
        }
        "edit" => {
            let id = item_id(cx, &args["item"])?;
            let mut change = fields(cx, args)?;
            change["id"] = json!(id);
            change["dup_ok"] = args["same_barcode_ok"].clone();
            let answer = accept(cx, items::save(cx, &change)?)?;
            let now = items::get(cx, &json!({ "id": id }))?["item"].take();
            Ok(Done::new(format!("Changed {}.", s(&now, "name")), json!({ "id": answer["id"], "item": now })))
        }
        "edit_many" => edit_many(cx, args),
        "delete" => {
            let list = item_ids(cx, &args["items"])?;
            let shelf = Shelf::load(cx, Which::Ids(&list))?;
            let names: Vec<String> = {
                let named = labels(cx, &shelf.items.iter().collect::<Vec<_>>())?;
                shelf.items.iter().map(|i| named[&i.id].clone()).collect()
            };
            let touches = shelf.items.iter().map(|i| format!("item {} {} {}", i.id, i.rev, i.stock)).collect();
            let stock: Vec<String> = shelf.items.iter().zip(&names).map(|(i, name)| format!("{name} {}", num::show(i.stock, num::QTY))).collect();
            let answer = items::delete(cx, &json!({ "ids": list }))?;
            let rows = vec![row(cx, "count", names.len().to_string()), row(cx, "what", few(cx, &names)), (cx.say("field.stock", &[]), few(cx, &stock))];
            Ok(Done::new(format!("{} items deleted. They can be restored.", answer["n"]), json!({ "n": answer["n"], "ids": list })).card(cx.say("card.items_delete", &[]), rows, touches))
        }
        "make_barcodes" => {
            let list = item_ids(cx, &args["items"])?;
            let answer = items::bulk_set(cx, &json!({ "ids": list, "field": "barcode_missing" }))?;
            let shelf = Shelf::load(cx, Which::Ids(&list))?;
            let now: Vec<Value> = shelf.items.iter().map(|i| json!({ "id": i.id, "name": i.name, "barcode": i.barcode })).collect();
            Ok(Done::new(format!("{} new barcodes.", answer["n"]), json!({ "n": answer["n"], "items": now })))
        }
        _ => {
            all_there("deleted item", &ids(args, "ids"), |id| Ok(items::one(cx, id)?.is_some_and(|i| i.deleted_at.is_some())))?;
            let answer = items::restore(cx, args)?;
            Ok(Done::new(format!("{} items restored.", answer["n"]), answer))
        }
    }
}

fn added(cx: &Cx, rows: Vec<Value>) -> Out<Done> {
    let answer = accept(cx, items::add_many(cx, &json!({ "items": rows }), 100)?)?;
    let shelf = Shelf::load(cx, Which::Ids(&ids(&answer, "ids")))?;
    let made: Vec<Value> = shelf.items.iter().map(|i| json!({ "id": i.id, "name": i.name, "sku": i.sku, "stock": num::qty(i.stock) })).collect();
    Ok(Done::new(format!("{} items added.", made.len()), json!({ "items": made })))
}

fn edit_many(cx: &Cx, args: &Value) -> Out<Done> {
    let list = item_ids(cx, &args["items"])?;
    let set = fields(cx, &args["set"])?;
    let mut puts: Vec<(String, Value)> = set.as_object().into_iter().flatten().filter(|(k, _)| ["name", "buy", "sell", "safety"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    puts.extend(set["values"].as_object().into_iter().flatten().map(|(id, v)| (format!("attr:{id}"), v.clone())));
    if puts.is_empty() {
        return Err(tell("`set` must not be empty"));
    }
    let before = Shelf::load(cx, Which::Ids(&list))?;
    let named = labels(cx, &before.items.iter().collect::<Vec<_>>())?;
    for (field, value) in &puts {
        accept(cx, items::bulk_set(cx, &json!({ "ids": list, "field": field, "value": value }))?)?;
    }
    let after = Shelf::load(cx, Which::Ids(&list))?;
    let none = cx.say("card.none", &[]);
    let read = |shelf: &Shelf, i: &items::Item, field: &str| {
        let v = match field {
            "name" => i.name.clone(),
            "buy" => num::show(i.buy, num::PRICE),
            "sell" => num::show(i.sell, num::PRICE),
            "safety" => i.safety.map_or(String::new(), |n| num::show(n, num::QTY)),
            _ => shelf.attrs.iter().find(|a| field == format!("attr:{}", a.id)).map(|a| shelf.value(i, a)).unwrap_or_default(),
        };
        if v.is_empty() { none.clone() } else { v }
    };
    let mut lines = vec![];
    for (field, _) in &puts {
        let label = before.attrs.iter().find(|a| *field == format!("attr:{}", a.id)).map_or_else(|| cx.say(&format!("field.{field}"), &[]), |a| a.name.clone());
        for (a, b) in before.items.iter().zip(&after.items) {
            lines.push(format!("{} · {label}: {} → {}", named[&a.id], read(&before, a, field), read(&after, b, field)));
        }
    }
    let touches = before.items.iter().map(|i| format!("item {} {}", i.id, i.rev)).collect();
    let rows = vec![row(cx, "count", list.len().to_string()), row(cx, "change", few(cx, &lines))];
    Ok(Done::new(format!("{} items changed.", list.len()), json!({ "n": list.len(), "ids": list })).card(cx.say("card.bulk", &[]), rows, touches))
}

fn guard(cx: &Cx, args: &Value) -> Out<Done> {
    let given = args["rows"].as_array().cloned().unwrap_or_default();
    let rows = given.iter().map(|r| Ok(json!({ "id": item_id(cx, &r["item"])?, "safety": r["safety"] }))).collect::<Out<Vec<_>>>()?;
    let list = ids(&json!({ "ids": rows.iter().map(|r| r["id"].clone()).collect::<Vec<_>>() }), "ids");
    if list.len() < rows.len() {
        return Err(tell("`rows` names an item twice. Nothing was done."));
    }
    let answer = accept(cx, safety::save(cx, &json!({ "rows": rows }))?)?;
    let shelf = Shelf::load(cx, Which::Ids(&list))?;
    let now: Vec<Value> = shelf.items.iter().map(|i| json!({ "id": i.id, "name": i.name, "stock": num::qty(i.stock), "safety": num::opt(i.safety), "status": status(i.stock, i.safety) })).collect();
    Ok(Done::new(format!("{} safety stocks saved.", answer["n"]), json!({ "items": now })))
}

fn alarm(cx: &Cx, args: &Value) -> Out<Done> {
    if let Some(t) = strings(args, "times").iter().find(|t| !safety::is_time(t)) {
        return Err(tell(format!("`{t}` is no time of the day like 09:00. Nothing was done.")));
    }
    let times = if args["times"].is_array() { args["times"].clone() } else { safety::alarm(cx.c)?["times"].clone() };
    let answer = safety::save_alarm(cx, &json!({ "on": args["on"], "times": times }))?;
    let said = if yes(&answer, "on") { format!("The notice comes at {} while the app is open.", strings(&answer, "times").join(", ")) } else { "The notice is off.".into() };
    Ok(Done::new(said, answer))
}

fn attribute(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    let known: Vec<i64> = attrs::list(cx.c)?.iter().map(|a| a.id).collect();
    match action {
        "add" => Ok(Done::new("Attribute added.", attrs::save(cx, &json!({ "name": args["name"], "kind": args["attr_kind"] }))?)),
        "rename" => Ok(Done::new("Attribute renamed.", attrs::save(cx, args)?)),
        "order" => {
            all_there("attribute", &ids(args, "ids"), |id| Ok(known.contains(&id)))?;
            Ok(Done::new("Attributes put in order.", attrs::order(cx, args)?))
        }
        _ => {
            let id = args["id"].as_i64().unwrap_or_default();
            let a = attrs::list(cx.c)?.into_iter().find(|a| a.id == id).ok_or_else(|| tell(format!("No attribute {id}.")))?;
            let answer = attrs::delete(cx, args)?;
            let rows = vec![row(cx, "what", &a.name), row(cx, "with_values", answer["n"].to_string())];
            let touches = vec![format!("attr {id} {} {}", a.name, answer["n"])];
            Ok(Done::new(format!("Deleted the attribute {}.", a.name), answer).card(cx.say("card.attr_delete", &[]), rows, touches))
        }
    }
}

fn partner(cx: &Cx, action: &str, args: &Value) -> Out<Done> {
    if ["add", "edit"].contains(&action) {
        let mut p = args.clone();
        p["dup_ok"] = args["same_name_ok"].clone();
        if args["partner_kind"].is_string() {
            p["kind"] = args["partner_kind"].clone();
        }
        return Ok(Done::new("Partner saved.", accept(cx, partners::save(cx, &p)?)?));
    }
    let mut found = vec![];
    for id in ids(args, "ids") {
        let what = if action == "restore" { "deleted partner" } else { "partner" };
        found.push(partners::get(cx.c, id)?.filter(|p| p["deleted_at"].is_null() == (action == "delete")).ok_or_else(|| tell(format!("No {what} {id}. Nothing was done.")))?);
    }
    if action == "restore" {
        return Ok(Done::new("Partners restored.", partners::mark(cx, args, None)?));
    }
    let names: Vec<String> = found.iter().map(|p| s(p, "name")).collect();
    let answer = partners::mark(cx, args, Some(cx.now))?;
    let rows = vec![row(cx, "count", names.len().to_string()), row(cx, "what", few(cx, &names))];
    let touches = found.iter().map(|p| format!("partner {} {}", p["id"], p["rev"])).collect();
    Ok(Done::new(format!("{} partners deleted. They can be restored.", answer["n"]), answer).card(cx.say("card.partner_delete", &[]), rows, touches))
}

fn example(cx: &Cx, action: &str) -> Out<Done> {
    if action == "load" {
        let answer = sample::load(cx)?;
        return Ok(Done::new(if yes(&answer, "added") { "Sample data added. It is made up." } else { "The sample data is there already." }, answer));
    }
    if !sample::there(cx)? {
        return Err(tell("There is no sample data."));
    }
    let info = sample::info(cx)?;
    let answer = sample::clear(cx)?;
    let what = cx.say("sample.clear_body", &[("items", info["items"].to_string()), ("txs", info["txs"].to_string())]);
    let kept = if info["kept"] == 0 { cx.say("card.none", &[]) } else { cx.say("sample.kept", &[("n", info["kept"].to_string())]) };
    Ok(Done::new("Sample data removed.", answer).card(cx.say("card.sample_clear", &[]), vec![row(cx, "what", what), row(cx, "kept", kept)], vec![info.to_string()]))
}
