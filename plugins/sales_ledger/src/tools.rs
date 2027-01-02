//! What an assistant can do here: the same data and actions as the screen, with the same checks. Amounts, quantities and rates are
//! written the way people write them. What cannot be taken back shows a card first: it is done for real, told, and rolled back, so
//! the card cannot differ from the work. When the ledger is no longer the one on the card, nothing is done.
use crate::app::App;
use crate::check::int;
use crate::contract::{self, Act, BOOK, CHASE, DOCUMENT, EDITS, Edit, LEDGER, MONTH_SALES, MOST, OF_CUSTOMER, OF_ITEM, ON_PAPER, OWED, RECEIVABLES, REPORT, SALES, merged};
use crate::customers::key;
use crate::cx::Cx;
use crate::reader::Book;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, opt, s};
use crate::{chase, customers, db, desk, draft, items, money, owed, sample, share};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Entries named on a card.
const NAMED: usize = 5;
/// The app gives up on a tool after two minutes.
const PATIENCE: Duration = Duration::from_secs(100);

fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// The arguments without what is null. Where null is a value of its own, such as an opening balance to remove, it stays.
fn meant(schema: &Value, v: &Value) -> Value {
    let stays = |k: &str| {
        let of = &schema["properties"][k];
        of.is_null() || of["type"].as_array().is_some_and(|t| t.iter().any(|t| t == "null"))
    };
    match v {
        Value::Object(o) => o.iter().filter(|(k, x)| !x.is_null() || stays(k)).map(|(k, x)| (k.clone(), meant(&schema["properties"][k.as_str()], x))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(|x| meant(&schema["items"], x)).collect(),
        _ => v.clone(),
    }
}

/// Whether arguments fit the schema the tool showed.
fn fits(schema: &Value, v: &Value, at: &str) -> Out<()> {
    let types: Vec<&str> = schema["type"].as_str().map_or_else(|| schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str).collect(), |t| vec![t]);
    let is = |t: &&str| match *t {
        "string" => v.is_string(),
        "integer" => int(v).is_some(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => v.is_null(),
    };
    let named = if at.is_empty() { "The arguments".to_string() } else { format!("`{at}`") };
    if !types.is_empty() && !types.iter().any(is) {
        return Err(tell(format!("{named} must be: {}", types.join(" or "))));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        return Err(tell(format!("{named} must be one of: {}", of.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))));
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
        if !(least..=most).contains(&(list.len() as u64)) {
            return Err(tell(format!("{named} must hold {least} to {most} entries")));
        }
        for (n, x) in list.iter().enumerate() {
            fits(&schema["items"], x, &format!("{at}[{n}]"))?;
        }
    }
    if let (Some(props), Some(given)) = (schema["properties"].as_object(), v.as_object()) {
        for (k, x) in given {
            let Some(of) = props.get(k) else {
                return Err(tell(format!("{named} does not take `{k}`. It takes: {}", props.keys().cloned().collect::<Vec<_>>().join(", "))));
            };
            fits(of, x, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") })?;
        }
        let missing = |k: &&str| v[*k].is_null() || v[*k].as_str().is_some_and(|t| t.trim().is_empty());
        if let Some(k) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(missing) {
            return Err(tell(format!("{named} needs `{k}`")));
        }
    }
    Ok(())
}

/// The action a call names, once its arguments fit it.
fn act_of(edit: &Edit, args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let Some(act) = edit.acts.iter().find(|a| a.name == name) else {
        let other = EDITS.iter().find(|e| e.acts.iter().any(|a| a.name == name)).map(|e| format!(" `{name}` is one of {}.", e.name)).unwrap_or_default();
        return Err(tell(format!("`action` must be one of: {}.{other}", edit.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))));
    };
    let takes: Vec<&str> = ["action"].iter().chain(act.needs).chain(act.may).copied().collect();
    only(args, name, &takes)?;
    let empty = |k: &&&str| args.get(**k).is_none_or(|v| v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_object().is_some_and(Map::is_empty));
    match act.needs.iter().find(empty) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
    }
}

/// What would have no effect is refused, or the answer would look as if it had.
fn only(args: &Value, of: &str, takes: &[&str]) -> Out<()> {
    match args.as_object().into_iter().flat_map(Map::keys).find(|k| !takes.contains(&k.as_str())) {
        Some(k) => {
            let other: Vec<&str> = takes.iter().filter(|t| !["action", "what"].contains(t)).copied().collect();
            let rest = if other.is_empty() { " nothing else".to_string() } else { format!(": {}", other.join(", ")) };
            Err(tell(format!("`{of}` does not take `{k}`. It takes{rest}")))
        }
        None => Ok(()),
    }
}

// ---- numbers, names and refusals

/// A number as people write it, as a whole number of `10^-places`.
fn scaled(v: &Value, places: u32, field: &str) -> Out<i64> {
    match v {
        Value::Number(n) => money::exact(&n.to_string(), places).ok_or_else(|| tell(format!("`{field}` must be a number with {places} decimals at most"))),
        _ => Err(tell(format!("`{field}` must be a number"))),
    }
}

fn plain(n: i64, places: u32) -> Value {
    let text = money::plain(n, places);
    let short = if places > 0 { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    serde_json::from_str(short).unwrap_or(Value::Null)
}

const MONEY: [&str; 29] = [
    "supply", "tax", "total", "left", "got", "balance", "overdue", "limit", "opening", "amount", "before", "after", "over", "carry", "sale", "paid", "end", "room", "month", "month_before",
    "receivable", "prepaid", "adjusted", "filled_other", "supply_before", "returns", "balance_before", "balance_after", "discount_amount",
];
/// Told only when true.
const FLAGS: [&str; 6] = ["hidden", "sample", "is_return", "no_tax", "edited", "fixed"];

/// The screen's values with amounts, quantities and rates as people write them, without what is empty.
fn human(cx: &Cx, v: &Value) -> Value {
    match v {
        Value::Array(list) => list.iter().map(|x| human(cx, x)).collect(),
        Value::Object(map) => {
            let one = |(k, x): (&String, &Value)| {
                let k = k.as_str();
                let x = match x.as_i64() {
                    Some(n) if MONEY.contains(&k) => plain(n, cx.places()),
                    Some(n) if k == "price" => plain(n, cx.places() + money::FINE),
                    Some(n) if k == "qty" => plain(n, 3),
                    Some(n) if ["tax_rate", "discount"].contains(&k) => plain(n, 2),
                    Some(n) if ["share", "change"].contains(&k) => plain(n, 1),
                    _ => human(cx, x),
                };
                let empty = x.is_null() || x == "" || (x == false && FLAGS.contains(&k));
                // Beside a title it counts the other lines of the sale, not rows left out.
                let k = if k == "more" && map.contains_key("title") { "more_lines" } else { k };
                (!empty).then(|| (k.to_string(), x))
            };
            Value::Object(map.iter().filter_map(one).collect())
        }
        _ => v.clone(),
    }
}

fn without(mut v: Value, keys: &[&str]) -> Value {
    if let Some(o) = v.as_object_mut() {
        keys.iter().for_each(|k| {
            o.remove(*k);
        });
    }
    v
}

fn list_of(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// One entry a name can mean: how it is told, and its keys.
struct Named {
    id: i64,
    shown: String,
    keys: Vec<String>,
}

/// The one a name means: the same name, else the only one with it as a part. Several are told, never chosen from.
fn choose(kind: &str, all: &[Named], given: &Value, k: &str, exact: bool) -> Out<Option<i64>> {
    if let Some(id) = int(given) {
        return all.iter().any(|n| n.id == id).then_some(Some(id)).ok_or_else(|| tell(format!("No {kind} has the id {id}.")));
    }
    let same: Vec<&Named> = all.iter().filter(|n| n.keys.iter().any(|x| x == k)).collect();
    let found = if !same.is_empty() || exact || k.chars().count() < 2 { same } else { all.iter().filter(|n| n.keys.iter().any(|x| x.contains(k))).collect() };
    match found[..] {
        [] => Ok(None),
        [one] => Ok(Some(one.id)),
        _ => {
            let some: Vec<String> = found.iter().take(10).map(|n| format!("{} (id {})", n.shown, n.id)).collect();
            let more = if found.len() > 10 { format!(" and {} more", found.len() - 10) } else { String::new() };
            Err(tell(format!("`{}` fits several {kind}s: {}{more}. Ask the user which one, then send its id.", given.as_str().unwrap_or_default(), some.join(", "))))
        }
    }
}

fn customer_or_none(cx: &Cx, given: &Value, exact: bool) -> Out<Option<i64>> {
    let all: Vec<Named> = Book::read(cx.c)?.customers.into_iter().map(|c| Named { id: c.id, keys: vec![key(&c.name)], shown: c.name }).collect();
    choose("customer", &all, given, &key(given.as_str().unwrap_or_default()), exact)
}

fn customer(cx: &Cx, given: &Value) -> Out<i64> {
    customer_or_none(cx, given, false)?.ok_or_else(|| tell(format!("No customer is named {given}. sales_ledger_book lists them.")))
}

fn customer_json(cx: &Cx, id: i64) -> Rpc {
    customers::shown(cx, Some(id), &owed::books(cx, Some(id), None)?)?.pop().ok_or_else(|| tell(format!("No customer has the id {id}.")))
}

fn item_or_none(cx: &Cx, given: &Value, exact: bool) -> Out<Option<i64>> {
    // Without the mark that parts name and spec, so a part of a name can be found.
    let bare = |name: &str| items::key(name, "").trim_end().to_string();
    let all: Vec<Named> = Book::read(cx.c)?
        .items
        .into_iter()
        .map(|i| {
            let full = format!("{} {}", i.name, i.spec).trim().to_string();
            Named { id: i.id, keys: vec![bare(&i.name), bare(&full)], shown: full }
        })
        .collect();
    choose("item", &all, given, &bare(given.as_str().unwrap_or_default()), exact)
}

fn item(cx: &Cx, given: &Value) -> Out<i64> {
    item_or_none(cx, given, false)?.ok_or_else(|| tell(format!("No item is named {given}. sales_ledger_book lists them.")))
}

fn sale(cx: &Cx, given: &Value) -> Out<i64> {
    let found = match given.as_str() {
        Some(number) => {
            let (date, seq) = number.trim().rsplit_once('-').unwrap_or_default();
            db::one(cx.c, "SELECT id FROM sales WHERE date = ?1 AND seq = ?2", (date, seq.parse::<i64>().unwrap_or(0)), |r| r.get(0))?
        }
        None => db::one(cx.c, "SELECT id FROM sales WHERE id = ?1", [int(given)], |r| r.get(0))?,
    };
    found.ok_or_else(|| tell(format!("There is no sale {given}. sales_ledger_sales finds ids and numbers.")))
}

fn each(cx: &Cx, given: &Value, of: fn(&Cx, &Value) -> Out<i64>) -> Out<Vec<i64>> {
    let mut out = vec![];
    for v in list_of(given) {
        let id = of(cx, v)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// What the ledger refused, in words.
fn refused(cx: &Cx, out: &Value) -> Option<String> {
    let wrong = out["wrong"].as_object()?;
    let words = |(field, why): (&String, &Value)| {
        let vars: Vec<(&str, String)> = why["vars"].as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v.as_str().map_or_else(|| v.to_string(), String::from))).collect();
        // Lines are counted from 1, as people do.
        let field = match field.splitn(3, '.').collect::<Vec<_>>()[..] {
            ["line", n, part] => format!("line {} `{part}`", n.parse::<usize>().unwrap_or(0) + 1),
            _ => format!("`{field}`"),
        };
        format!("{field}: {}", cx.texts.t("en", why["key"].as_str().unwrap_or_default(), &vars))
    };
    Some(wrong.iter().map(words).collect::<Vec<_>>().join("; "))
}

/// Saves through the screen's own door. A refusal ends the call, and with it everything done before.
fn save(cx: &Cx, method: &str, args: &Value, what: &str) -> Rpc {
    let out = desk::run(cx, method, args)?;
    match refused(cx, &out) {
        Some(why) => Err(tell(format!("{what}{why}. Nothing was changed."))),
        None => Ok(out),
    }
}

// ---- reading

fn answer(summary: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": summary.into(), "result": result }))
}

/// The filters the screen has, with names looked up.
fn filters(cx: &Cx, args: &Value) -> Rpc {
    let mut out = json!({});
    if opt(args, "period").is_some_and(|p| p != "custom") && !(args["from"].is_null() && args["to"].is_null()) {
        return Err(tell("`from` and `to` go only with `period` custom, or without `period`"));
    }
    if opt(args, "split").is_some_and(|by| by == opt(args, "group").unwrap_or("customer".into())) {
        return Err(tell("`split` must be another one than `group`, which is customer when it is left out"));
    }
    for k in ["from", "to"] {
        if let Some(day) = opt(args, k) {
            crate::day::read(&day).ok_or_else(|| tell(format!("`{k}` must be a day as YYYY-MM-DD")))?;
            out[k] = json!(day);
        }
    }
    if out["from"].as_str().zip(out["to"].as_str()).is_some_and(|(from, to)| from > to) {
        return Err(tell("`from` is after `to`"));
    }
    if !args["customer"].is_null() {
        out["customer_id"] = json!(customer(cx, &args["customer"])?);
    }
    if !args["item"].is_null() {
        // Lines can hold a name that is no item.
        let lone = "SELECT count(*) FROM sale_lines WHERE item_id IS NULL AND name = ?1";
        match (item_or_none(cx, &args["item"], false)?, args["item"].as_str()) {
            (Some(id), _) => out["item_id"] = json!(id),
            (None, Some(name)) if db::count(cx.c, lone, [name.trim()])? > 0 => out["item_name"] = json!(name.trim()),
            _ => return item(cx, &args["item"]).map(Value::from),
        }
    }
    for k in ["status", "text", "period", "group", "split", "limit", "offset"].iter().filter(|k| !args[**k].is_null()) {
        out[*k] = args[*k].clone();
    }
    Ok(out)
}

fn sales(cx: &Cx, args: &Value) -> Rpc {
    if !args["sale"].is_null() {
        only(args, "sale", &["sale"])?;
        let got = desk::run(cx, "sale.get", &json!({ "id": sale(cx, &args["sale"])? }))?;
        let said = format!("{}, {}, {}.", s(&got["sale"], "number"), s(&got["sale"], "customer"), cx.show(int(&got["sale"]["total"]).unwrap_or(0)));
        return answer(said, human(cx, &got));
    }
    let mut given = filters(cx, args)?;
    given["limit"] = json!(int(&args["limit"]).unwrap_or(50).clamp(1, MOST as i64));
    let got = desk::run(cx, "sales.list", &given)?;
    let (rows, count) = (list_of(&got["rows"]).len(), int(&got["count"]).unwrap_or(0));
    let more = count - rows as i64 - int(&args["offset"]).unwrap_or(0).clamp(0, count);
    let mut out = human(cx, &got);
    (out["more"], out["currency"]) = (json!(more), json!(cx.cur));
    answer(format!("{count} sales, {} in all, {rows} shown.", cx.show(int(&got["total"]).unwrap_or(0))), out)
}

fn receivables(cx: &Cx, args: &Value) -> Rpc {
    if !args["customer"].is_null() {
        let id = customer(cx, &args["customer"])?;
        let who = customer_json(cx, id)?;
        let mut out = json!({ "currency": cx.cur, "open": owed::book(cx, id, None)?.open_json() });
        for k in ["id", "name", "phone", "balance", "overdue", "overdue_days", "limit", "term", "last_paid", "sample"] {
            out[k] = who[k].clone();
        }
        return answer(format!("{} owes {}, {} of it overdue.", s(&who, "name"), cx.show(int(&who["balance"]).unwrap_or(0)), cx.show(int(&who["overdue"]).unwrap_or(0))), human(cx, &out));
    }
    let mut all: Vec<Value> = customers::shown(cx, None, &owed::books(cx, None, None)?)?.into_iter().filter(|c| c["balance"] != 0).collect();
    all.sort_by_key(|c| std::cmp::Reverse((int(&c["overdue"]), int(&c["balance"]))));
    let sum = |k: &str| all.iter().filter_map(|c| int(&c[k])).filter(|n| *n > 0).sum::<i64>();
    let (receivable, overdue) = (sum("balance"), sum("overdue"));
    let prepaid: i64 = all.iter().filter_map(|c| int(&c["balance"])).filter(|n| *n < 0).map(|n| -n).sum();
    let rows: Vec<Value> = all.iter().take(MOST).map(|c| json!({ "id": c["id"], "name": c["name"], "balance": c["balance"], "overdue": c["overdue"], "overdue_days": c["overdue_days"], "limit": c["limit"], "last_paid": c["last_paid"], "sample": c["sample"] })).collect();
    let out = json!({ "currency": cx.cur, "receivable": receivable, "overdue": overdue, "prepaid": prepaid, "customers": rows, "more": all.len() - rows.len() });
    answer(format!("{} to receive, {} of it overdue.", cx.show(receivable), cx.show(overdue)), human(cx, &out))
}

fn month_sales(cx: &Cx, args: &Value) -> Rpc {
    let found = share::month_sales(cx, args).map_err(|f| if f.1 == "bad.date" { tell("`month` must be YYYY-MM") } else { f })?;
    answer(format!("Sales of {} without tax: {}.", s(&found, "month"), cx.show(found["supply"].as_i64().unwrap_or(0))), found)
}

fn owed_on_day(cx: &Cx, args: &Value) -> Rpc {
    let found = share::receivables(cx, args).map_err(|f| if f.1 == "bad.date" { tell("`day` must be a day as YYYY-MM-DD") } else { f })?;
    answer(format!("{} customers with a balance at the end of {}.", list_of(&found["rows"]).len(), s(&found, "day")), found)
}

fn ledger(cx: &Cx, args: &Value) -> Rpc {
    const ROWS: usize = 200;
    let got = desk::run(cx, "ledger", &filters(cx, args)?)?;
    let more = list_of(&got["rows"]).len().saturating_sub(ROWS);
    let mut out = got.clone();
    out["rows"] = json!(got["rows"].as_array().map(|r| &r[more..]));
    out["customer"] = json!({ "id": got["customer"]["id"], "name": got["customer"]["name"], "limit": got["customer"]["limit"] });
    let mut out = human(cx, &out);
    (out["more"], out["currency"]) = (json!(more), json!(cx.cur));
    answer(format!("{}: balance {}.", s(&got["customer"], "name"), cx.show(int(&got["end"]).unwrap_or(0))), out)
}

fn report(cx: &Cx, args: &Value) -> Rpc {
    let got = desk::run(cx, "report", &filters(cx, args)?)?;
    let mut out = human(cx, &got);
    let cut = |rows: &Value, most: usize| -> (Vec<Value>, usize) {
        let all = list_of(rows);
        (all.iter().take(most).map(|r| without(r.clone(), &["key", "filter"])).collect(), all.len().saturating_sub(most))
    };
    let (mut rows, more) = cut(&out["rows"], MOST);
    for row in &mut rows {
        let (parts, more) = cut(&row["parts"], 20);
        *row = without(std::mem::take(row), &["parts"]);
        if !parts.is_empty() {
            (row["parts"], row["more_parts"]) = (json!(parts.into_iter().map(|p| without(p, &["parts"])).collect::<Vec<_>>()), json!(more));
        }
    }
    (out["rows"], out["more"], out["currency"], out["sample"]) = (json!(rows), json!(more), json!(cx.cur), sample::now(cx)?["on"].clone());
    answer(format!("{} to {}: {} without tax.", s(&got, "from"), s(&got, "to"), cx.show(int(&got["supply"]).unwrap_or(0))), out)
}

fn book(cx: &Cx, args: &Value) -> Rpc {
    let what = s(args, "what");
    let takes: &[&str] = match what.as_str() {
        "settings" => &["what"],
        "price_history" => &["what", "item", "customer"],
        _ => &["what", "text", "offset"],
    };
    only(args, &what, takes)?;
    match what.as_str() {
        "settings" => {
            let p = crate::prefs::get(cx.c)?;
            let out = json!({ "company": p.us, "currency": cx.cur, "currency_open": crate::prefs::currency_open(cx.c)?, "tax_rate": p.tax_rate, "tax": p.tax_mode, "term": p.term.json(), "statement_shows": p.show,
                "today": crate::day::write(cx.today), "sample": sample::now(cx)?["on"] });
            answer(format!("Settings. Currency {}.", cx.cur), human(cx, &out))
        }
        "price_history" => {
            if args["item"].is_null() {
                return Err(tell("`price_history` needs `item`"));
            }
            let who = if args["customer"].is_null() { None } else { Some(customer(cx, &args["customer"])?) };
            let got = desk::run(cx, "price.history", &json!({ "item_id": item(cx, &args["item"])?, "customer_id": who }))?;
            let left = |k: &str| int(&got["count"][k]).unwrap_or(0) - list_of(&got[k]).len() as i64;
            answer("The last prices, at most 5 each.", human(cx, &json!({ "currency": cx.cur, "customer": got["here"], "others": got["others"], "more": { "customer": left("here"), "others": left("others") } })))
        }
        _ => {
            let all = if what == "items" { items::shown(cx)? } else { customers::shown(cx, None, &owed::books(cx, None, None)?)? };
            let find = key(&s(args, "text"));
            let found: Vec<Value> = all.into_iter().filter(|x| args["text"].is_null() || key(&format!("{}{}", s(x, "name"), s(x, "spec"))).contains(&find)).collect();
            let from = int(&args["offset"]).unwrap_or(0).max(0) as usize;
            let rows: Vec<Value> = found.iter().skip(from).take(MOST).map(|x| human(cx, x)).collect();
            let more = found.len().saturating_sub(from + rows.len());
            answer(format!("{} {what}, {} shown.", found.len(), rows.len()), json!({ "currency": cx.cur, &what: rows, "more": more }))
        }
    }
}

fn document(cx: &Cx, args: &Value, outside: bool) -> Rpc {
    let what = s(args, "what");
    let takes: &[&str] = match what.as_str() {
        "statement" => &["what", "sales", "save"],
        "sales_csv" => &["what", "customer", "item", "from", "to", "status", "text"],
        "receivables_csv" => &["what", "customer", "text"],
        "report_csv" => &["what", "period", "from", "to", "group", "split", "customer", "item"],
        _ => &["what", "customer", "from", "to"],
    };
    only(args, &what, takes)?;
    let mut result = json!({});
    let mut said = String::new();
    let made = match what.strip_suffix("_csv") {
        _ if what == "statement" => {
            let ids = each(cx, &args["sales"], sale)?;
            if ids.is_empty() {
                return Err(tell("`statement` needs `sales`"));
            }
            let shown = desk::run(cx, "statement", &json!({ "ids": ids }))?;
            result = without(human(cx, &shown), &["html"]);
            said = format!("Statement {} for {}.", s(&shown, "number"), s(&shown, "customer"));
            if args["save"] == true { Some(desk::run(cx, "statement.file", &json!({ "ids": ids }))?) } else { None }
        }
        of => {
            let mut given = filters(cx, args)?;
            if what.starts_with("ledger") && args["customer"].is_null() {
                return Err(tell(format!("`{what}` needs `customer`")));
            }
            given["what"] = json!(of);
            Some(desk::run(cx, if of.is_some() { "export" } else { "ledger.file" }, &given)?)
        }
    };
    let Some(made) = made else { return answer(said, result) };
    let (file, name) = (s(&made, "file"), s(&made, "name"));
    result["file"] = json!(name);
    let said = format!("{said} File made: {name}.").trim().to_string();
    if outside {
        result["path"] = json!(cx.data.join(&file).to_string_lossy());
        return answer(said, result);
    }
    Ok(json!({ "summary": said, "result": result, "files": [file] }))
}

/// The messages to customers. A model writes them in the background, as for the screen; this only waits for it.
fn messages(app: &Arc<App>, args: &Value, patience: Duration) -> Rpc {
    let had = app.read(None, chase::shown)?;
    let tone = opt(args, "tone").or(opt(&had, "tone")).unwrap_or_else(|| "soft".into());
    let (rewrite, writing, same) = (args["rewrite"] == true, had["writing"] == true, had["tone"] == tone.as_str());
    let good = !had.is_null() && !writing && same && had["stale"] != true;
    if rewrite || !(good || writing && same) {
        let run = app.write(|cx| {
            // Looked at once more: the user may have changed one since.
            if chase::shown(cx)?["edited"] == true {
                return Err(tell("The user changed these messages, and writing them again drops that. Ask first, then use `rewrite_messages` of sales_ledger_edit_message, which shows a card in the app. Without another `tone`, messages that still fit the ledger are given as they are."));
            }
            chase::begin(cx, &json!({ "tone": tone }))
        })?;
        compose(app, run);
    }
    written(app, patience)
}

fn compose(app: &Arc<App>, run: String) {
    let app = app.clone();
    thread::spawn(move || chase::work(&app, &run));
}

/// The messages once they are written.
fn written(app: &Arc<App>, patience: Duration) -> Rpc {
    let since = Instant::now();
    loop {
        let now = app.read(None, chase::shown)?;
        if now["writing"] != true {
            let rows = list_of(&now["rows"]);
            let said = match rows.len() {
                0 => "Nobody is overdue.".to_string(),
                n => format!("Messages for {n} customers, the most urgent first. Nothing was sent."),
            };
            return app.read(None, |cx| answer(said, merged(human(cx, &without(now.clone(), &["writing", "at"])), json!({ "currency": cx.cur }))));
        }
        if since.elapsed() > patience {
            return answer("Still writing. Call sales_ledger_chase in a moment.", json!({ "writing": true }));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

// ---- changing

/// What an action did, and how a card tells it.
#[derive(Default)]
struct Done {
    said: String,
    result: Value,
    card: Vec<(String, String)>,
    /// Everything the card depends on, in no language.
    basis: Value,
}

fn done(said: impl Into<String>, result: Value) -> Out<Done> {
    Ok(Done { said: said.into(), result, ..Done::default() })
}

fn stamp(act: &Act, basis: &Value) -> String {
    let mut h = DefaultHasher::new();
    (act.name, basis.to_string()).hash(&mut h);
    format!("{:x}", h.finish())
}

/// A line as the sale form has it.
fn form_line(cx: &Cx, v: &Value, at: &str) -> Rpc {
    let field = |k: &str| format!("{at}{k}");
    let price = |k: &str| scaled(&v[k], cx.places() + money::FINE, &field(k));
    let note = s(v, "note");
    if !v["discount"].is_null() {
        let off = price("discount")?;
        if off <= 0 {
            return Err(tell(format!("`{}` must be above 0", field("discount"))));
        }
        return Ok(json!({ "discount": true, "name": "", "qty": money::QTY, "price": -off, "by": "hand", "note": note }));
    }
    let given = &v["item"];
    let (new, plain_name) = (v["new_item"] == true, v["name_only"] == true);
    if given.is_null() || v["qty"].is_null() {
        return Err(tell(format!("Each line needs `item` and `qty`, or `discount` ({at})")));
    }
    let id = if plain_name { None } else { item_or_none(cx, given, new)? };
    if id.is_none() && !new && !plain_name {
        return Err(tell(format!("No item is named {given}. Ask the user, then send `new_item`: true to make it, or `name_only`: true to write just the name. Nothing was changed.")));
    }
    let mut out = json!({ "item_id": id, "name": "", "qty": scaled(&v["qty"], 3, &field("qty"))?, "price": null, "by": "auto", "note": note });
    if id.is_none() {
        let name = given.as_str().map_or_else(|| given.to_string(), String::from);
        (out["name"], out["spec"], out["unit"], out["new_item"]) = (json!(name), json!(s(v, "spec")), json!(s(v, "unit")), json!(new));
    }
    if !v["price"].is_null() {
        (out["price"], out["by"]) = (json!(price("price")?), json!("hand"));
    }
    if v["no_tax"].is_boolean() {
        out["no_tax"] = v["no_tax"].clone();
    }
    Ok(out)
}

fn form_lines(cx: &Cx, given: &Value, at: &str) -> Out<Vec<Value>> {
    list_of(given).iter().enumerate().map(|(n, v)| form_line(cx, v, &format!("{at}lines[{n}]."))).collect()
}

fn same_line(a: &Value, b: &Value) -> bool {
    if a["item_id"].is_null() && b["item_id"].is_null() { key(&s(a, "name")) == key(&s(b, "name")) } else { a["item_id"] == b["item_id"] }
}

/// The form of a sale to add.
fn new_form(cx: &Cx, v: &Value, at: &str) -> Rpc {
    let who = customer_or_none(cx, &v["customer"], v["new_customer"] == true)?;
    if who.is_none() && v["new_customer"] != true {
        return Err(tell(format!("No customer is named {}. Ask the user, then send `new_customer`: true to make it. Nothing was added.", v["customer"])));
    }
    let lines = form_lines(cx, &v["lines"], at)?;
    let mut form = json!({ "tax_mode": opt(v, "tax"), "lines": lines });
    if v["same_as_last"] == true {
        let last = desk::run(cx, "sale.form", &json!({ "as": "last", "customer_id": who }))?;
        if last.is_null() {
            return Err(tell(format!("{} has no earlier sale to copy. Nothing was added.", v["customer"])));
        }
        let mut copied = last["lines"].as_array().cloned().unwrap_or_default();
        for l in lines {
            match copied.iter().position(|c| same_line(c, &l)) {
                Some(n) if l["qty"] == 0 => drop(copied.remove(n)),
                Some(n) => {
                    copied[n]["qty"] = l["qty"].clone();
                    if l["by"] == "hand" {
                        copied[n]["price"] = l["price"].clone();
                    }
                    if l["no_tax"].is_boolean() {
                        copied[n]["no_tax"] = l["no_tax"].clone();
                    }
                    if l["note"] != "" {
                        copied[n]["note"] = l["note"].clone();
                    }
                }
                None if l["qty"] == 0 => {}
                None => copied.push(l),
            }
        }
        form["lines"] = json!(copied);
        if form["tax_mode"].is_null() {
            form["tax_mode"] = last["tax_mode"].clone();
        }
    }
    (form["customer_id"], form["customer_name"]) = (json!(who), v["customer"].clone());
    (form["date"], form["due"], form["memo"]) = (json!(opt(v, "date").unwrap_or_else(|| crate::day::write(cx.today))), json!(opt(v, "due")), json!(s(v, "memo")));
    Ok(form)
}

/// A sale that was just saved, short.
fn saved(cx: &Cx, id: i64, before: i64) -> Rpc {
    let got = desk::run(cx, "sale.get", &json!({ "id": id }))?["sale"].take();
    let mut out = json!({ "balance_before": before, "balance_after": owed::balance(cx, int(&got["customer_id"]).unwrap_or(0))? });
    for k in ["id", "number", "date", "customer_id", "customer", "supply", "tax", "total", "due", "memo"] {
        out[k] = got[k].clone();
    }
    out["lines"] = list_of(&got["lines"]).iter().map(|l| json!({ "name": l["name"], "spec": l["spec"], "qty": l["qty"], "unit": l["unit"], "price": l["price"], "total": l["total"] })).collect();
    Ok(human(cx, &out))
}

fn add_sales(cx: &Cx, args: &Value) -> Out<Done> {
    let mut out: Vec<Value> = vec![];
    let mut over = vec![];
    for (n, v) in list_of(&args["sales"]).iter().enumerate() {
        let what = format!("Sale {}: ", n + 1);
        let mut form = new_form(cx, v, &format!("sales[{n}].")).map_err(|f| Fault(f.0, format!("{what}{}", f.1)))?;
        let there = draft::sold_already(cx, &form)?;
        let before = int(&form["customer_id"]).map_or(Ok(0), |id| owed::balance(cx, id))?;
        let mut got = save(cx, "sale.save", &form, &what)?;
        if let Some(by) = int(&got["over"]).filter(|_| args["allow_over"] != true) {
            over.push(format!("{what}{} would be {} over the limit", s(&customer_json(cx, int(&form["customer_id"]).unwrap_or(0))?, "name"), cx.show(by)));
        }
        if !got["over"].is_null() {
            form["allow_over"] = json!(true);
            got = save(cx, "sale.save", &form, &what)?;
        }
        let mut told = saved(cx, int(&got["id"]).unwrap_or(0), before)?;
        if there {
            told["same_one_was_there"] = json!(true);
        }
        out.push(told);
    }
    if !over.is_empty() {
        return Err(tell(format!("{}. Nothing was added. Tell the user, and send `allow_over`: true only when they want it anyway.", over.join("; "))));
    }
    let twice = if out.iter().any(|o| !o["same_one_was_there"].is_null()) { " Tell the user about those with `same_one_was_there`: the same sale was in the ledger already." } else { "" };
    done(format!("{} sales added.{twice}", out.len()), json!({ "added": out, "currency": cx.cur }))
}

fn return_sale(cx: &Cx, args: &Value) -> Out<Done> {
    let of = sale(cx, &args["sale"])?;
    let mut form = desk::run(cx, "sale.form", &json!({ "as": "return", "id": of }))?;
    if !args["lines"].is_null() {
        let mut back = vec![];
        for l in form_lines(cx, &args["lines"], "")? {
            let sold = list_of(&form["lines"]).iter().find(|f| same_line(f, &l)).cloned().ok_or_else(|| tell(format!("The sale has no such line: {}. Nothing was added.", args["lines"][back.len()]["item"])))?;
            let qty = int(&l["qty"]).filter(|q| *q > 0).ok_or_else(|| tell("The quantities to return must be above 0"))?;
            back.push(merged(sold, if l["by"] == "hand" { json!({ "qty": -qty, "price": l["price"] }) } else { json!({ "qty": -qty }) }));
        }
        form["lines"] = json!(back);
    }
    if let Some(date) = opt(args, "date") {
        form["date"] = json!(date);
    }
    form["memo"] = json!(s(args, "memo"));
    let over = desk::run(cx, "sale.check", &form)?["return_over"].clone();
    let before = owed::balance(cx, int(&form["customer_id"]).unwrap_or(0))?;
    form["allow_over"] = json!(true);
    let got = save(cx, "sale.save", &form, "")?;
    let mut told = saved(cx, int(&got["id"]).unwrap_or(0), before)?;
    let many = !list_of(&over).is_empty();
    if many {
        told["more_than_sold"] = over;
    }
    done(format!("Return added.{}", if many { " It takes back more than was sold of some items: tell the user." } else { "" }), told)
}

/// The balances of these customers now.
fn balances(cx: &Cx, ids: &[i64]) -> Out<Vec<(i64, String, i64)>> {
    let mut out: Vec<(i64, String, i64)> = vec![];
    for id in ids {
        if !out.iter().any(|x| x.0 == *id) {
            let name = db::one(cx.c, "SELECT name FROM customers WHERE id = ?1", [id], |r| r.get(0))?.unwrap_or_default();
            out.push((*id, name, owed::balance(cx, *id)?));
        }
    }
    Ok(out)
}

/// The first few lines, and how many more there are.
fn few(say: &Cx, lines: Vec<String>) -> String {
    let more = lines.len().saturating_sub(NAMED);
    let mut out: Vec<String> = lines.into_iter().take(NAMED).collect();
    if more > 0 {
        out.push(say.t("card.more", &[("n", more.to_string())]));
    }
    out.join("\n")
}

fn moved(say: &Cx, before: &[(i64, String, i64)], after: &[(i64, String, i64)]) -> String {
    few(say, before.iter().zip(after).map(|(b, a)| format!("{}: {} → {}", b.1, say.show(b.2), say.show(a.2))).collect())
}

fn money_of(say: &Cx, v: &Value) -> String {
    say.show(int(v).unwrap_or(0))
}

fn label(say: &Cx, k: &str) -> String {
    say.t(k, &[])
}

/// One sale on one line of a card.
fn sale_line(say: &Cx, v: &Value) -> String {
    format!("{} · {} · {}", s(v, "number"), s(v, "customer"), money_of(say, &v["total"]))
}

fn sale_text(say: &Cx, v: &Value) -> String {
    let mut out = vec![format!("{} · {} · {}", s(v, "date"), s(v, "customer"), label(say, &format!("tax.{}", s(v, "tax_mode"))))];
    let line = |l: &Value| {
        let name = [s(l, "name"), s(l, "spec")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        let note = [s(l, "note")].iter().filter(|x| !x.is_empty()).map(|x| format!(" · {x}")).collect::<String>();
        let no_tax = if l["no_tax"] == true { format!(" · {}", label(say, "form.no_tax")) } else { String::new() };
        let gap = if ["ko", "ja", "zh-Hans"].contains(&say.lang.as_str()) || s(l, "unit").is_empty() { "" } else { " " };
        format!("{name} {}{gap}{} × {}{no_tax}{note}", money::qty(int(&l["qty"]).unwrap_or(0), &say.lang), s(l, "unit"), say.price(int(&l["price"]).unwrap_or(0)))
    };
    out.push(few(say, list_of(&v["lines"]).iter().map(line).collect()));
    out.push(format!("{} {} · {} {}", label(say, "form.total"), money_of(say, &v["total"]), label(say, "form.due"), s(v, "due")));
    out.extend(opt(v, "memo"));
    out.join("\n")
}

fn payment_text(cx: &Cx, say: &Cx, v: &Value) -> Out<String> {
    let mut out = vec![s(v, "date"), s(v, "customer"), money_of(say, &v["amount"]), label(say, &format!("method.{}", s(v, "method")))];
    out.extend(opt(v, "payer"));
    if let Some(id) = int(&v["sale_id"]) {
        out.push(crate::sales::load(cx, id)?.number());
    }
    out.extend(opt(v, "memo"));
    Ok(out.join(" · "))
}

fn whose(v: &Value) -> i64 {
    int(&v["customer_id"]).unwrap_or(0)
}

fn update_sale(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let (id, set) = (sale(cx, &args["sale"])?, &args["sale_set"]);
    let get = || Ok::<_, Fault>(desk::run(cx, "sale.get", &json!({ "id": id }))?["sale"].take());
    let was = get()?;
    let mut form = desk::run(cx, "sale.form", &json!({ "as": "edit", "id": id }))?;
    if !set["customer"].is_null() {
        form["customer_id"] = json!(customer(cx, &set["customer"])?);
    }
    for (k, to) in [("date", "date"), ("tax", "tax_mode"), ("memo", "memo")] {
        if set[k].is_string() {
            form[to] = json!(s(set, k));
        }
    }
    // Another day or customer has another last day to pay.
    if opt(set, "due").is_some() || form["date"] != was["date"] || form["customer_id"] != was["customer_id"] {
        form["due"] = json!(opt(set, "due"));
    }
    if !set["lines"].is_null() {
        form["lines"] = json!(form_lines(cx, &set["lines"], "sale_set.")?);
    }
    let over = int(&desk::run(cx, "sale.check", &form)?["over"]).unwrap_or(0);
    let ids = [whose(&was), whose(&form)];
    let before = balances(cx, &ids)?;
    form["allow_over"] = json!(true);
    save(cx, "sale.save", &form, "")?;
    let (now, after) = (get()?, balances(cx, &ids)?);
    let mut card = vec![
        (label(say, "card.which"), sale_line(say, &was)),
        (label(say, "card.before"), sale_text(say, &was)),
        (label(say, "card.after"), sale_text(say, &now)),
        (label(say, "card.balance"), moved(say, &before, &after)),
    ];
    if over > 0 {
        card.push((label(say, "card.over"), say.show(over)));
    }
    let basis = json!([was, now, before, after, over]);
    Ok(Done { said: "Sale changed.".into(), result: json!({ "before": human(cx, &was), "sale": human(cx, &now) }), card, basis })
}

fn delete_sales(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let ids = each(cx, &args["sale_refs"], sale)?;
    let gone = ids.iter().map(|id| Ok(desk::run(cx, "sale.get", &json!({ "id": id }))?["sale"].take())).collect::<Out<Vec<_>>>()?;
    let who: Vec<i64> = gone.iter().map(whose).collect();
    let links = desk::run(cx, "sale.delete_check", &json!({ "ids": ids }))?;
    let before = balances(cx, &who)?;
    desk::run(cx, "sale.delete", &json!({ "ids": ids }))?;
    let after = balances(cx, &who)?;
    let mut card = vec![
        (label(say, "card.count"), gone.len().to_string()),
        (label(say, "card.which"), few(say, gone.iter().map(|g| sale_line(say, g)).collect())),
        (label(say, "card.balance"), moved(say, &before, &after)),
    ];
    let tied = int(&links["payments"]).unwrap_or(0) + int(&links["returns"]).unwrap_or(0);
    if tied > 0 {
        card.push((label(say, "card.links"), format!("{tied} · {}", label(say, "card.links_cut"))));
    }
    let numbers: Vec<String> = gone.iter().map(|g| s(g, "number")).collect();
    Ok(Done { said: format!("{} sales removed.", gone.len()), result: json!({ "removed": numbers, "balances": balance_json(cx, &before, &after) }), card, basis: json!([gone, before, after, links]) })
}

fn balance_json(cx: &Cx, before: &[(i64, String, i64)], after: &[(i64, String, i64)]) -> Vec<Value> {
    before.iter().zip(after).map(|(b, a)| human(cx, &json!({ "customer": b.1, "balance_before": b.2, "balance_after": a.2 }))).collect()
}

/// The fields of a payment as the screen sends them.
fn payment_form(cx: &Cx, v: &Value, at: &str) -> Rpc {
    let mut out = json!({});
    if !v["customer"].is_null() {
        out["customer_id"] = json!(customer(cx, &v["customer"])?);
    }
    if !v["amount"].is_null() {
        out["amount"] = json!(scaled(&v["amount"], cx.places(), &format!("{at}amount"))?);
    }
    for k in ["date", "method", "payer", "memo"].iter().filter(|k| v[**k].is_string()) {
        out[*k] = json!(s(v, k));
    }
    if let Some(of) = v.get("sale") {
        out["sale_id"] = if of.is_null() { Value::Null } else { json!(sale(cx, of)?) };
    }
    Ok(out)
}

fn add_payments(cx: &Cx, args: &Value) -> Out<Done> {
    let (mut new, mut there) = (vec![], vec![]);
    let book = Book::read(cx.c)?;
    // All are looked up first: two alike in one call are two payments, not one that is already there.
    for (n, v) in list_of(&args["payments"]).iter().enumerate() {
        let what = |f: Fault| Fault(f.0, format!("Payment {}: {} Nothing was added.", n + 1, f.1));
        let mut form = payment_form(cx, v, &format!("payments[{n}].")).map_err(what)?;
        if form["customer_id"].is_null() {
            let payer = s(v, "payer");
            let id = book.who(&payer, None).ok_or_else(|| what(tell(if payer.is_empty() { "It needs `customer` or `payer`.".into() } else { format!("No customer pays under the name `{payer}`. Ask the user which customer it is and send `customer`.") })))?;
            form["customer_id"] = json!(id);
        }
        if form["date"].is_null() {
            form["date"] = json!(crate::day::write(cx.today));
        }
        form["id"] = Value::Null;
        if args["allow_duplicate"] != true && desk::run(cx, "payment.check", &form)?["same"] == true { there.push(form) } else { new.push((n, form)) }
    }
    let named = |form: &Value| Ok::<_, Fault>(json!({ "customer": balances(cx, &[whose(form)])?[0].1, "date": form["date"], "amount": form["amount"], "payer": form["payer"] }));
    let mut added = vec![];
    for (n, form) in &new {
        let got = save(cx, "payment.save", form, &format!("Payment {}: ", n + 1))?;
        added.push(human(cx, &merged(named(form)?, json!({ "id": got["id"], "balance_before": got["before"], "balance_after": got["after"] }))));
    }
    let left = there.iter().map(|f| Ok(human(cx, &named(f)?))).collect::<Out<Vec<_>>>()?;
    let more = if left.is_empty() { String::new() } else { format!(" {} already there and left out: send them again with `allow_duplicate` only when the user says so.", left.len()) };
    done(format!("{} payments added.{more}", added.len()), json!({ "added": added, "already_there": left, "currency": cx.cur }))
}

fn payment(cx: &Cx, id: &Value) -> Rpc {
    desk::run(cx, "payment.get", &json!({ "id": id })).map_err(|_| tell(format!("There is no payment {id}. sales_ledger_ledger gives the ids.")))
}

fn update_payment(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let was = payment(cx, &args["payment_id"])?;
    let mut form = payment_form(cx, &args["payment_set"], "payment_set.")?;
    form["id"] = was["id"].clone();
    // The sale it paid is one of the customer it had.
    if !form["customer_id"].is_null() && form["customer_id"] != was["customer_id"] && form.get("sale_id").is_none() {
        form["sale_id"] = Value::Null;
    }
    let ids = [whose(&was), int(&form["customer_id"]).unwrap_or_else(|| whose(&was))];
    let before = balances(cx, &ids)?;
    save(cx, "payment.save", &form, "")?;
    let (now, after) = (payment(cx, &was["id"])?, balances(cx, &ids)?);
    let card = vec![
        (label(say, "card.before"), payment_text(cx, say, &was)?),
        (label(say, "card.after"), payment_text(cx, say, &now)?),
        (label(say, "card.balance"), moved(say, &before, &after)),
    ];
    Ok(Done { said: "Payment changed.".into(), result: json!({ "before": human(cx, &was), "payment": human(cx, &now) }), card, basis: json!([was, now, before, after]) })
}

fn delete_payments(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let ids = crate::check::ids(&json!({ "ids": args["payment_ids"] }));
    let gone = ids.iter().map(|id| payment(cx, &json!(id))).collect::<Out<Vec<_>>>()?;
    let who: Vec<i64> = gone.iter().map(whose).collect();
    let before = balances(cx, &who)?;
    let lines = gone.iter().map(|g| payment_text(cx, say, g)).collect::<Out<Vec<_>>>()?;
    desk::run(cx, "payment.delete", &json!({ "ids": ids }))?;
    let after = balances(cx, &who)?;
    let card = vec![(label(say, "card.count"), gone.len().to_string()), (label(say, "card.which"), few(say, lines)), (label(say, "card.balance"), moved(say, &before, &after))];
    Ok(Done { said: format!("{} payments removed.", gone.len()), result: json!({ "removed": ids, "balances": balance_json(cx, &before, &after) }), card, basis: json!([gone, before, after]) })
}

fn term(v: &Value) -> Value {
    if v == "next_month_end" { json!({ "kind": v, "days": 0 }) } else { json!({ "kind": "days", "days": int(v) }) }
}

/// What a field holds, or nothing when it is empty.
fn held<'a>(of: &'a Value, k: &str) -> Option<&'a Value> {
    Some(&of[k]).filter(|v| !v.is_null() && v.as_str().is_none_or(|t| !t.trim().is_empty()) && v.as_array().is_none_or(|l| !l.is_empty()))
}

fn item_json(cx: &Cx, id: i64) -> Rpc {
    items::shown(cx)?.into_iter().find(|i| i["id"] == json!(id)).ok_or_else(|| tell(format!("No item has the id {id}.")))
}

/// Whether a change takes out something that was written down, also one name of several.
fn takes_out(was: &Value, given: &Value, k: &str) -> bool {
    given.get(k).is_some() && held(was, k).is_some_and(|had| held(given, k).is_none_or(|new| list_of(had).iter().any(|x| !list_of(new).contains(x))))
}

fn clear_values(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let (what, id) = if args["item"].is_null() { ("customer", customer(cx, &args["customer"])?) } else { ("item", item(cx, &args["item"])?) };
    let read = || if what == "item" { item_json(cx, id) } else { customer_json(cx, id) };
    let was = read()?;
    let of: &[&str] = if what == "item" { &OF_ITEM } else { &OF_CUSTOMER };
    let asked: Vec<&str> = list_of(&args["fields"]).iter().filter_map(Value::as_str).collect();
    let fields: Vec<&str> = of.iter().copied().filter(|k| asked.contains(k) && held(&was, k).is_some()).collect();
    if fields.is_empty() {
        return Err(tell("These fields are empty already. Nothing was changed."));
    }
    let empty = |k: &&str| (k.to_string(), if ["limit", "discount", "price"].contains(k) { Value::Null } else if *k == "payers" { json!([]) } else { json!("") });
    save(cx, &format!("{what}.save"), &merged(json!({ "id": id }), Value::Object(fields.iter().map(empty).collect())), "")?;
    let told = |k: &str| match k {
        "limit" => money_of(say, &was[k]),
        "price" => say.price(int(&was[k]).unwrap_or(0)),
        "discount" => money::rate(int(&was[k]).unwrap_or(0), &say.lang),
        "payers" => list_of(&was[k]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        _ => s(&was, k),
    };
    let rows = |of: &dyn Fn(&str) -> String| fields.iter().map(|k| format!("{}: {}", label(say, &format!("{what}.{k}")), of(k))).collect::<Vec<_>>().join("\n");
    let name = format!("{} {}", s(&was, "name"), s(&was, "spec")).trim().to_string();
    let card = vec![(label(say, "card.which"), name), (label(say, "card.before"), rows(&told)), (label(say, "card.after"), rows(&|_| label(say, "card.empty")))];
    let basis = json!([id, was["name"], fields.iter().map(|k| json!([k, was[*k]])).collect::<Vec<_>>()]);
    Ok(Done { said: "Fields emptied.".into(), result: json!({ "cleared": fields, what: human(cx, &read()?) }), card, basis })
}

/// Adds or changes several. `what` is `customer` or `item`. What would empty a field is refused: that needs a card.
fn save_many(cx: &Cx, given: &Value, what: &str) -> Out<Done> {
    let (mut added, mut changed) = (vec![], vec![]);
    for (n, v) in list_of(given).iter().enumerate() {
        let here = format!("{} {}: ", if what == "item" { "Item" } else { "Customer" }, n + 1);
        let old = if v[what].is_null() { None } else { Some(if what == "item" { item(cx, &v[what])? } else { customer(cx, &v[what])? }) };
        if old.is_some() && !(v["opening"].is_null() && v["opening_date"].is_null()) {
            return Err(tell(format!("{here}the opening balance of a customer that is there changes with `set_opening`. Nothing was changed.")));
        }
        if let Some(id) = old {
            let was = if what == "item" { item_json(cx, id)? } else { customer_json(cx, id)? };
            let of: &[&str] = if what == "item" { &OF_ITEM } else { &OF_CUSTOMER };
            if let Some(k) = of.iter().find(|k| takes_out(&was, v, k)) {
                return Err(tell(format!("{here}this would take out what `{k}` holds. `clear_values` does that, once the user approves its card. Nothing was changed.")));
            }
        }
        let mut form = without(v.clone(), &["customer", "item"]);
        for (k, places) in [("limit", cx.places()), ("opening", cx.places()), ("price", cx.places() + money::FINE), ("discount", 2)] {
            if v[k].is_number() {
                form[k] = json!(scaled(&v[k], places, k).map_err(|f| Fault(f.0, format!("{here}{}. Nothing was changed.", f.1)))?);
            }
        }
        if !v["term"].is_null() {
            form["term"] = term(&v["term"]);
        }
        let kept: Map<String, Value> = form.as_object().into_iter().flatten().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), x.clone())).collect();
        let mut form = Value::Object(kept);
        if let Some(id) = old {
            form["id"] = json!(id);
        }
        let id = save(cx, &format!("{what}.save"), &form, &here)?["id"].take();
        if old.is_some() { changed.push(id) } else { added.push(id) }
    }
    let of = |ids: &[Value]| -> Out<Vec<Value>> {
        let all = if what == "item" { items::shown(cx)? } else { customers::shown(cx, None, &owed::books(cx, None, None)?)? };
        Ok(all.iter().filter(|x| ids.contains(&x["id"])).map(|x| human(cx, x)).collect())
    };
    done(format!("{} {what}s added, {} changed.", added.len(), changed.len()), json!({ "added": of(&added)?, "changed": of(&changed)? }))
}

fn set_opening(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let id = customer(cx, &args["customer"])?;
    let was = customer_json(cx, id)?;
    let amount = if args["amount"].is_null() { None } else { Some(scaled(&args["amount"], cx.places(), "amount")?) };
    let date = opt(args, "date").or(opt(&was, "opening_date"));
    if amount.is_some() && date.is_none() {
        return Err(tell("`set_opening` needs `date`: the day the amount was owed. Entries before it are refused."));
    }
    save(cx, "customer.save", &json!({ "id": id, "opening": amount, "opening_date": date }), "")?;
    let now = customer_json(cx, id)?;
    let told = |c: &Value| if c["opening"].is_null() { label(say, "card.empty") } else { format!("{} ({})", money_of(say, &c["opening"]), s(c, "opening_date")) };
    let card = vec![
        (label(say, "card.which"), s(&was, "name")),
        (label(say, "card.before"), told(&was)),
        (label(say, "card.after"), told(&now)),
        (label(say, "card.balance"), format!("{} → {}", money_of(say, &was["balance"]), money_of(say, &now["balance"]))),
    ];
    let short = |c: &Value| json!({ "opening": c["opening"], "opening_date": c["opening_date"], "balance": c["balance"] });
    Ok(Done { said: "Opening balance set.".into(), result: human(cx, &json!({ "customer": was["name"], "was": short(&was), "now": short(&now) })), card, basis: json!([id, was["name"], short(&was), short(&now)]) })
}

fn delete_named(cx: &Cx, say: &Cx, given: &Value, what: &str) -> Out<Done> {
    let ids = each(cx, given, if what == "item" { item } else { customer })?;
    let table = format!("{what}s");
    let sql = format!("SELECT {} FROM {table} WHERE id = ?1", if what == "item" { "trim(name || ' ' || spec)" } else { "name" });
    let mut names: Vec<String> = vec![];
    for id in &ids {
        names.push(db::one(cx.c, &sql, [id], |r| r.get(0))?.unwrap_or_default());
        if int(&desk::run(cx, &format!("{what}.deals"), &json!({ "id": id }))?["deals"]).unwrap_or(0) > 0 {
            return Err(tell(format!("`{}` has entries, so it cannot be removed. `hide_{table}` takes it out of the lists. Nothing was removed.", names[names.len() - 1])));
        }
    }
    desk::run(cx, &format!("{what}.delete"), &json!({ "ids": ids }))?;
    let card = vec![(label(say, "card.count"), ids.len().to_string()), (label(say, "card.which"), few(say, names.clone()))];
    Ok(Done { said: format!("{} {table} removed.", ids.len()), result: json!({ "removed": names }), card, basis: json!([ids, names]) })
}

/// Each setting with its label and its value in words.
fn setting_rows(cx: &Cx, say: &Cx) -> Out<Vec<(String, String)>> {
    let p = crate::prefs::get(cx.c)?;
    let mut out: Vec<(String, String)> = ["name", "reg_no", "owner", "address", "phone", "account"]
        .iter()
        .map(|k| (label(say, &format!("prefs.{}", if *k == "name" { "company" } else { k })), s(&p.us, k)))
        .collect();
    let term = if p.term.kind == "days" { format!("{} {}", label(say, "customer.term_days"), p.term.days) } else { label(say, "customer.term_month") };
    out.extend([
        (label(say, "prefs.currency"), crate::prefs::currency(cx.c, &cx.lang)?),
        (label(say, "prefs.tax_rate"), money::rate(p.tax_rate, &say.lang)),
        (label(say, "prefs.tax_mode"), label(say, &format!("tax.{}", p.tax_mode))),
        (label(say, "prefs.term"), term),
    ]);
    out.extend(ON_PAPER.iter().map(|k| (format!("{}: {}", label(say, "prefs.statement"), label(say, &format!("prefs.show_{k}"))), if p.show[*k] != false { "O".into() } else { "X".into() })));
    Ok(out)
}

fn save_settings(cx: &Cx, say: &Cx, args: &Value) -> Out<Done> {
    let given = &args["settings"];
    let mut form = json!({});
    for (k, to) in [("company", "us"), ("statement_shows", "show"), ("currency", "currency"), ("tax", "tax_mode")] {
        if !given[k].is_null() {
            form[to] = given[k].clone();
        }
    }
    if !given["tax_rate"].is_null() {
        form["tax_rate"] = json!(scaled(&given["tax_rate"], 2, "tax_rate")?);
    }
    if !given["term"].is_null() {
        form["term"] = term(&given["term"]);
    }
    let raw = || Ok::<_, Fault>(json!([crate::prefs::get(cx.c)?.json(), crate::prefs::currency(cx.c, &cx.lang)?]));
    let (was, before) = (raw()?, setting_rows(cx, say)?);
    save(cx, "settings.save", &form, "")?;
    let (now, after) = (raw()?, setting_rows(cx, say)?);
    let or_empty = |t: &String| if t.is_empty() { label(say, "card.empty") } else { t.clone() };
    let changed: Vec<_> = before.iter().zip(&after).filter(|(b, a)| b != a).collect();
    // All on one card: it holds twelve rows, and there are more settings.
    let lines = |after: bool| changed.iter().map(|(b, a)| if after { a } else { b }).map(|(k, v)| format!("{k}: {}", or_empty(v))).collect::<Vec<_>>().join("
");
    let card = vec![(label(say, "card.before"), lines(false)), (label(say, "card.after"), lines(true))];
    Ok(Done { said: "Settings changed.".into(), result: json!({ "changed": changed.len() }), card, basis: json!([was, now]) })
}

fn hide(cx: &Cx, args: &Value, what: &str, ids: Vec<i64>) -> Out<Done> {
    let on = args["on"] != false;
    let n = desk::run(cx, &format!("{what}.hide"), &json!({ "ids": ids, "on": on }))?["n"].take();
    done(format!("{n} {what}s {}.", if on { "hidden" } else { "shown again" }), json!({ "ids": ids, "hidden": on }))
}

/// Does the action in the open transaction. `say` is the ledger in the language of the card.
fn perform(cx: &Cx, say: &Cx, act: &Act, args: &Value) -> Out<Done> {
    match act.name {
        "add_sales" => add_sales(cx, args),
        "return_sale" => return_sale(cx, args),
        "update_sale" => update_sale(cx, say, args),
        "delete_sales" => delete_sales(cx, say, args),
        "add_payments" => add_payments(cx, args),
        "update_payment" => update_payment(cx, say, args),
        "delete_payments" => delete_payments(cx, say, args),
        "save_customers" => save_many(cx, &args["customers"], "customer"),
        "set_opening" => set_opening(cx, say, args),
        "hide_customers" => hide(cx, args, "customer", each(cx, &args["customer_refs"], customer)?),
        "delete_customers" => delete_named(cx, say, &args["customer_refs"], "customer"),
        "save_items" => save_many(cx, &args["items"], "item"),
        "hide_items" => hide(cx, args, "item", each(cx, &args["item_refs"], item)?),
        "clear_values" => clear_values(cx, say, args),
        "delete_items" => delete_named(cx, say, &args["item_refs"], "item"),
        "save_settings" => save_settings(cx, say, args),
        "write_message" => {
            let id = customer(cx, &args["customer"])?;
            desk::run(cx, "chase.edit", &json!({ "customer_id": id, "text": args["text"] })).map_err(|_| tell("There is no kept message to this customer. sales_ledger_chase writes them."))?;
            done("Message kept. It was not sent.", json!({ "customer_id": id }))
        }
        "rewrite_messages" => {
            let now = chase::shown(cx)?;
            let lost: Vec<Value> = list_of(&now["rows"]).iter().filter(|r| r["edited"] == true).map(|r| json!([r["name"], r["text"]])).collect();
            if lost.is_empty() {
                return Err(tell("No kept message was changed, so nothing would be lost. sales_ledger_chase with `rewrite` writes them again."));
            }
            let tone = opt(args, "tone").or(opt(&now, "tone")).unwrap_or_else(|| "soft".into());
            let run = chase::begin(cx, &json!({ "tone": tone }))?;
            let names = lost.iter().map(|r| r[0].as_str().unwrap_or_default().to_string()).collect();
            let card = vec![(label(say, "card.count"), lost.len().to_string()), (label(say, "card.which"), few(say, names)), (label(say, "chase.tone"), label(say, &format!("chase.{tone}"))), (label(say, "card.after"), label(say, "chase.again_body"))];
            Ok(Done { said: String::new(), result: json!(run), card, basis: json!([lost, tone]) })
        }
        "load_sample" => {
            let n = desk::run(cx, "sample.load", args).map_err(|f| if f.1 == "error.not_empty" { tell("There are customers or sales already, so the sample cannot be added.") } else { f })?;
            done("Sample entries added. They are made up.", n)
        }
        "clear_sample" => {
            let now = sample::now(cx)?;
            if now["on"] != true {
                return Err(tell("There is no sample to remove."));
            }
            let before = balances(cx, &db::all(cx.c, "SELECT id FROM customers WHERE sample = 1 ORDER BY id", [], |r| r.get(0))?)?;
            let n = desk::run(cx, "sample.clear", args)?["n"].take();
            let mut card = vec![(label(say, "card.count"), n.to_string()), (label(say, "card.which"), few(say, before.iter().map(|b| b.1.clone()).collect()))];
            if now["own"] != 0 {
                card.push((label(say, "card.own"), now["own"].to_string()));
            }
            Ok(Done { said: format!("Sample removed: {n} entries."), result: json!({ "removed": n, "own_entries_removed": now["own"] }), card, basis: json!([now, n, before]) })
        }
        _ => Err(tell("unknown action")),
    }
}

/// A locale key as words: the screen's own faults can reach a tool too.
fn in_words(app: &App, f: Fault) -> Fault {
    match f.1.strip_prefix("error.").filter(|k| !k.contains(' ')) {
        Some("changed") => tell("The ledger changed after the user approved this, so nothing was done. Call it again to show a new card."),
        Some("same_customer") => tell("One statement can hold only sales of the same customer."),
        Some(_) => Fault(f.0, app.env().texts.t("en", &f.1, &[])),
        None => f,
    }
}

fn run(app: &Arc<App>, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (tool, args) = asked(name, args)?;
    if let Some(edit) = EDITS.iter().find(|e| e.name == name) {
        let act = act_of(edit, &args)?;
        fits(&tool["inputSchema"], &args, "")?;
        if outside && act.asks {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
        }
        if act.asks && given.is_none() {
            return Err(tell("This needs the user's approval on a card in the app. Nothing was done."));
        }
        let done = app.write(|cx| {
            let done = perform(cx, cx, act, &args)?;
            if act.asks && given != Some(&json!(stamp(act, &done.basis))) { Err(crate::rpc::user("error.changed")) } else { Ok(done) }
        })?;
        if act.name == "rewrite_messages" {
            compose(app, done.result.as_str().unwrap_or_default().to_string());
            return written(app, PATIENCE);
        }
        return answer(done.said, done.result);
    }
    fits(&tool["inputSchema"], &args, "")?;
    match name {
        SALES => app.read(None, |cx| sales(cx, &args)),
        RECEIVABLES => app.read(None, |cx| receivables(cx, &args)),
        LEDGER => app.read(None, |cx| ledger(cx, &args)),
        REPORT => app.read(None, |cx| report(cx, &args)),
        BOOK => app.read(None, |cx| book(cx, &args)),
        MONTH_SALES => app.read(None, |cx| month_sales(cx, &args)),
        OWED => app.read(None, |cx| owed_on_day(cx, &args)),
        DOCUMENT => app.read(None, |cx| document(cx, &args, outside)),
        CHASE => messages(app, &args, PATIENCE),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

/// The tool of a call, and the arguments as they are meant.
fn asked(name: &str, args: &Value) -> Out<(Value, Value)> {
    let tool = contract::list(false).into_iter().find(|t| t["name"] == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let args = if args.is_null() { json!({}) } else { meant(&tool["inputSchema"], args) };
    Ok((tool, args))
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| in_words(app, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &Arc<App>, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        let (tool, args) = asked(name, args)?;
        let act = act_of(edit, &args)?;
        fits(&tool["inputSchema"], &args, "")?;
        let mut told = None;
        let end = app.write(|cx| {
            let say = Cx { c: cx.c, lang: lang.into(), today: cx.today, texts: cx.texts.clone(), data: cx.data.clone(), cur: cx.cur.clone() };
            told = Some(perform(cx, &say, act, &args)?);
            // The error takes back what was only tried.
            Err::<(), _>(tell("only a card"))
        });
        let Some(done) = told else { return Err(end.err().unwrap_or_else(|| tell("no card"))) };
        let rows: Vec<Value> = done.card.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": app.env().texts.t(lang, &format!("card.{}", act.name), &[]), "rows": rows, "stamp": stamp(act, &done.basis) }))
    };
    make().map_err(|f| in_words(app, f))
}
