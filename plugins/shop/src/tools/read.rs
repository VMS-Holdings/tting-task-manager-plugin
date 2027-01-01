//! What an assistant reads: the rows of the screens, with names in place of the ids only the screens use. People are masked.
use super::desk::Desk;
use super::setup::more;
use super::{one_of, schema, tell, text};
use crate::app::App;
use crate::rpc::{Out, int, opt, s};
use crate::util::today;
use crate::{buyers, collect, db, inquiries, mask, pool, sell};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::Arc;

const STEPS: [&str; 7] = ["link", "buy", "bought", "ship", "moving", "done", "cancel"];

pub fn tools() -> Vec<Value> {
    let limit = json!({ "type": "integer", "minimum": 1, "maximum": 200, "description": "How many rows. Default 50." });
    let shop = text("Only this shop, by its name.");
    let read = |name: &str, about: &str, props: Value| json!({ "name": name, "description": about, "inputSchema": schema(props, &[]), "annotations": { "readOnlyHint": true } });
    vec![
        read("shop_today", "The shop's day in numbers: orders and profit of today, how many orders are in each step, late ones, listings and stock that need a look, and inquiries waiting.", json!({})),
        read("shop_setup", "What is set up: the shops, the suppliers, the ways of shipping and their rules, courier names, where products and inquiries come from, how prices are worked out and what runs by itself. Other tools take these names. Also how long contacts stay and the favorites of the side menu. Amounts are in `currency`.", json!({})),
        read("shop_finds", "Collected products that are waiting to be put in the product pool.", json!({
            "search": text("Words in the name or the supplier's number."), "state": one_of(&["new", "kept", "dropped"], "Default new."), "limit": limit })),
        read("shop_products", "Products in the pool with suppliers, cost in the base currency, options and stock. `there`: the supplier's stock, null when it is not known.", json!({
            "search": text("Words in the name, the product number or the SKU."), "stock": one_of(&["ok", "low", "out"], "Only products with an option in this state."), "limit": limit })),
        read("shop_listings", "Products on sale in each shop: price, calculated price (`calc`), profit per piece (`net`), what was sold in the last 14 days and why a sale stopped. Amounts are in the base currency.", json!({
            "search": text("Words in the product name or number."), "shop": shop, "state": one_of(&["wait", "on", "halt", "off", "check"], "wait: not uploaded yet, on: on sale, halt: paused, off: ended, check: the shop did not take it. `why` gives the reason: out is sold out, end discontinued, hand paused by a person, gone deleted in the shop."), "limit": limit })),
        read("shop_orders", "Order lines with the step they are in, the shipping way and the profit. Names are masked and addresses show the city only.", json!({
            "search": text("Order number, product name, buyer number or tracking number."), "shop": shop, "step": one_of(&STEPS, "link: no product joined yet, buy: to order from the supplier, bought: waiting for a tracking number, ship: ready to send, moving: on the way."),
            "from": text("First day, YYYY-MM-DD. Default: 30 days ago. Orders that are not finished always come."), "to": text("Last day, YYYY-MM-DD. Default: today."), "limit": limit })),
        read("shop_buys", "What is bought from suppliers, for an order or for our warehouse. `foreign` is the sum in the supplier's currency, `base` in ours.", json!({
            "search": text("Purchase number, order number or product name."), "supplier": text("Only this supplier, by its name."), "state": one_of(&["buy", "bought", "in"], "buy: to order, bought: ordered, in: received."), "limit": limit })),
        read("shop_buyers", "Buyers with how often and how much they bought. Contacts are masked.", json!({
            "search": text("Buyer number, or the last four digits of a phone number."), "group": one_of(&["first", "again", "away", "same"], "first: one order, again: more than one, away: none for 60 days. same: pairs that look like one person."), "limit": limit })),
        read("shop_inquiries", "Inquiries with the conversation, the order they are about and the draft answer. Names are masked. `other`: the writer names an order that may not be theirs, so say nothing about it. `tried`: an answer was sent and nobody knows whether it arrived.", json!({
            "state": one_of(&["new", "sent", "done"], "Default new."), "kind": one_of(&inquiries::KINDS, "What it is about."), "id": text("One inquiry."), "limit": limit })),
    ]
}

fn has(v: &Value, words: &str, keys: &[&str]) -> bool {
    let hay = keys.iter().map(|k| v[*k].as_str().unwrap_or_default().to_lowercase()).collect::<Vec<_>>().join(" ");
    words.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

fn cut(rows: Vec<Value>, args: &Value, what: &str) -> (String, Value) {
    let limit = Some(int(args, "limit")).filter(|n| *n > 0).unwrap_or(50).min(200) as usize;
    let all = rows.len();
    let some: Vec<Value> = rows.into_iter().take(limit).collect();
    (format!("{} of {all} {what}.", some.len()), json!(some))
}

/// Names for the ids of a row, and none of the ids that no tool takes.
fn named(d: &Desk, mut r: Value) -> Value {
    if r["order"].is_object() {
        r["order"] = named(d, r["order"].take());
    }
    let Some(o) = r.as_object_mut() else { return r };
    let mut take = |k: &str| o.remove(k).and_then(|v| v.as_str().map(String::from)).filter(|x| !x.is_empty());
    let [shop, supplier, way, product, sku] = ["channel_id", "supplier_id", "way_id", "product_id", "sku_id"].map(&mut take);
    for k in ["order_id", "buyer_id", "line_id", "source_id", "offer_id"] {
        take(k);
    }
    let product = product.and_then(|id| d.goods.get(&id));
    let names = [
        ("shop", shop.map(|id| d.shop_name(&id))),
        ("supplier", supplier.and_then(|id| d.goods.suppliers.get(&id)).map(|v| v.name.clone())),
        ("way", way.and_then(|id| d.ways.iter().find(|w| w.1.id == id)).map(|w| w.0.clone())),
        ("product_no", product.map(|p| p.no.clone())),
        ("sku", product.and_then(|p| p.skus.iter().find(|k| Some(&k.id) == sku.as_ref())).map(|k| k.code.clone())),
    ];
    for (k, v) in names {
        if let Some(v) = v {
            o.insert(k.into(), json!(v));
        }
    }
    r
}

fn without(mut r: Value, keys: &[&str]) -> Value {
    if let Some(o) = r.as_object_mut() {
        keys.iter().for_each(|k| drop(o.remove(*k)));
    }
    r
}

fn only(r: &Value, keys: &[&str]) -> Value {
    json!(keys.iter().map(|k| (k.to_string(), r[*k].clone())).collect::<Map<_, _>>())
}

fn product(d: &Desk, mut r: Value) -> Value {
    r["pictures"] = json!(r["images"].as_array().map_or(0, Vec::len));
    let using = r["offer_id"].clone();
    let mut r = named(d, without(r, &["id", "images"]));
    for o in r["offers"].as_array_mut().into_iter().flatten() {
        o["now"] = json!(o["id"] == using);
        *o = named(d, without(o.take(), &["id"]));
    }
    for k in r["skus"].as_array_mut().into_iter().flatten() {
        *k = without(k.take(), &["id"]);
    }
    r["listed"] = json!(r["listed"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|id| d.shop_name(id)).collect::<Vec<_>>());
    r
}

fn buyer(d: &Desk, r: Value) -> Value {
    let shops: Vec<String> = r["channels"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|id| d.shop_name(id)).collect();
    let mut r = without(r, &["id", "channels"]);
    r["shops"] = json!(shops);
    r
}

fn setup(app: &Arc<App>, d: &Desk) -> Out<Value> {
    let m = app.call("base.meta", &json!({}))?;
    let more = more(d, &m);
    let each = |k: &str, keys: &[&str]| -> Vec<Value> { m[k].as_array().into_iter().flatten().map(|r| named(d, only(r, keys))).collect() };
    let shops: Vec<Value> = m["channels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["gone"] == false)
        .map(|r| {
            let mut out = only(r, &["name", "kind", "way", "currency", "fee", "seller", "on", "goods", "last_at", "error"]);
            (out["unpaid"], out["missing_access"]) = (json!(r["config"]["unpaid"] == true), r["detail"].clone());
            out
        })
        .collect();
    let inlets: Vec<Value> = m["inlets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let mut out = only(r, &["name", "kind", "on", "last_at", "wait", "error"]);
            if r["kind"] == "file" {
                (out["url"], out["mall"]) = (r["url"].clone(), json!(opt(&r["config"], "mall").unwrap_or("auto".into())));
            }
            out
        })
        .collect();
    let ways: Vec<Value> = d.ways.iter().map(|(name, w)| json!({ "name": name, "sender": w.sender, "courier": w.carrier, "fee": w.fee, "free_from": w.free, "far_fee": w.far, "days": w.days, "combine": w.pack })).collect();
    Ok(json!({
        "currency": m["base"], "currency_can_change": m["base_locked"] == false, "price": m["price"], "rates": m["fx"]["rates"], "rates_day": m["fx"]["day"], "rates_shown": more["shown"],
        "contacts_stay_years": m["keep"]["years"], "favorites": more["favorites"], "shops": shops,
        "suppliers": each("suppliers", &["no", "name", "cur", "way", "local", "intl", "send", "how", "tel", "using"]),
        "shipping_ways": ways, "shipping_rules": more["rules"], "couriers": m["carriers"],
        "sources": each("sources", &["name", "kind", "supplier_id", "config", "every", "on", "last_at", "got", "error"]),
        "inquiry_sources": inlets,
        "runs_by_itself": each("jobs", &["id", "when", "on", "last_at", "error"]),
    }))
}

/// `None`: not a tool that reads.
pub fn read(app: &Arc<App>, name: &str, args: &Value) -> Out<Option<(String, Value)>> {
    if !tools().iter().any(|t| t["name"] == name) {
        return Ok(None);
    }
    let d = Desk::open(app)?;
    let (c, goods, q) = (&d.c, &d.goods, s(args, "search"));
    let shop = opt(args, "shop").map(|x| d.shop(&x).map(|x| x.id.clone())).transpose()?;
    let is = |r: &Value, k: &str, v: &Option<String>| v.as_ref().is_none_or(|v| r[k] == json!(v));
    Ok(Some(match name {
        "shop_today" => ("Today, in the base currency.".into(), app.call("base.home", &json!({}))?),
        "shop_setup" => ("What is set up.".into(), setup(app, &d)?),
        "shop_finds" => {
            let state = opt(args, "state").or(Some("new".into()));
            let rows = collect::find_rows(c, goods)?
                .into_iter()
                .filter(|r| is(r, "state", &state) && has(r, &q, &["name", "no"]))
                .map(|r| {
                    let same = r["same"]["id"].as_str().and_then(|id| goods.get(id)).map(|p| json!({ "no": p.no, "name": p.name }));
                    let mut r = named(&d, r);
                    r["same"] = json!(same);
                    r
                })
                .collect();
            cut(rows, args, "collected products")
        }
        "shop_products" => {
            let state = opt(args, "stock");
            let rows = pool::rows(c, goods)?
                .into_iter()
                .filter(|r| {
                    let skus = r["skus"].as_array().cloned().unwrap_or_default();
                    let codes = json!({ "x": skus.iter().map(|k| s(k, "code")).collect::<Vec<_>>().join(" "), "name": r["name"], "raw": r["raw"], "no": r["no"] });
                    has(&codes, &q, &["x", "name", "raw", "no"]) && state.as_deref().is_none_or(|t| skus.iter().any(|k| k["state"] == t || (t == "out" && k["state"] == "end")))
                })
                .map(|r| product(&d, r))
                .collect();
            cut(rows, args, "products")
        }
        "shop_listings" => {
            let state = opt(args, "state");
            let rows = sell::listing_rows(c, goods, &app.pricing(c)?)?
                .into_iter()
                .filter(|r| is(r, "channel_id", &shop) && is(r, "state", &state))
                .map(|r| {
                    let name = r["product_id"].as_str().and_then(|id| goods.get(id)).map(|p| p.name.clone());
                    let mut r = named(&d, r);
                    r["product"] = json!(name);
                    r
                })
                .filter(|r| has(r, &q, &["product", "product_no"]))
                .collect();
            cut(rows, args, "listings")
        }
        "shop_orders" => {
            let step = opt(args, "step");
            let from = opt(args, "from").unwrap_or_else(|| (chrono::Local::now() - chrono::Duration::days(30)).format("%Y-%m-%d").to_string());
            let to = opt(args, "to").unwrap_or_else(today);
            if let Some(day) = [&from, &to].into_iter().find(|x| chrono::NaiveDate::parse_from_str(x, "%Y-%m-%d").is_err()) {
                return Err(tell(format!("`{day}` is not a day. Write it as YYYY-MM-DD.")));
            }
            let rows = sell::order_rows(c, goods, &from, &to, None)?
                .into_iter()
                .filter(|r| is(r, "channel_id", &shop) && is(r, "state", &step) && has(r, &q, &["no", "name", "given", "buyer_no", "track"]))
                .map(|r| named(&d, r))
                .collect();
            cut(rows, args, "order lines")
        }
        "shop_buys" => {
            let state = opt(args, "state");
            let supplier = opt(args, "supplier").map(|x| d.supplier(&x).map(|v| v.id.clone())).transpose()?;
            let rows = sell::buy_rows(c, goods)?
                .into_iter()
                .filter(|r| is(r, "supplier_id", &supplier) && is(r, "state", &state) && has(r, &q, &["no", "order_no", "name"]))
                .map(|r| {
                    let of = r["product_id"].as_str().and_then(|id| goods.get(id)).and_then(|p| p.offers.iter().find(|o| r["supplier_id"] == json!(o.supplier_id)));
                    let url = of.map(|o| o.url.clone()).filter(|u| !u.is_empty());
                    let mut r = named(&d, without(r, &["id"]));
                    r["url"] = json!(url);
                    r
                })
                .collect();
            cut(rows, args, "purchases")
        }
        "shop_buyers" => {
            let group = opt(args, "group");
            let known: HashMap<String, [String; 3]> = db::all(c, "SELECT id, name, tel, email FROM buyers", [], |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?, r.get(3)?])))?.into_iter().collect();
            let hide = |mut r: Value| {
                let of = known.get(&s(&r, "id")).cloned().unwrap_or_default();
                r["note"] = json!(mask::hide(&s(&r, "note"), &[("name", &of[0]), ("phone", &of[1]), ("email", &of[2])]));
                buyer(&d, r)
            };
            if group.as_deref() == Some("same") {
                let same = app.call("buyers.same", &json!({}))?;
                let pairs = same.as_array().into_iter().flatten().map(|r| json!({ "a": hide(r["a"].clone()), "b": hide(r["b"].clone()), "by": r["by"] })).collect();
                return Ok(Some(cut(pairs, args, "pairs")));
            }
            let rows = buyers::list(c)?.into_iter().filter(|r| has(r, &q, &["no", "tail"]) && is(r, "group", &group)).map(hide).collect();
            cut(rows, args, "buyers")
        }
        "shop_inquiries" => {
            let (id, kind) = (opt(args, "id"), opt(args, "kind"));
            let state = opt(args, "state").or_else(|| id.is_none().then(|| "new".to_string()));
            let inlets: HashMap<String, String> = inquiries::inlet_rows(c)?.iter().map(|i| (s(i, "id"), s(i, "name"))).collect();
            let rows = inquiries::rows(c, -1, true)?
                .into_iter()
                .filter(|r| is(r, "id", &id) && is(r, "kind", &kind) && is(r, "state", &state))
                .map(|r| {
                    let from = inlets.get(&s(&r, "inlet_id")).cloned();
                    let mut r = named(&d, without(r, &["inlet_id"]));
                    r["from"] = json!(from);
                    if r["tried"]["at"].is_null() {
                        r = without(r, &["tried"]);
                    }
                    r
                })
                .collect();
            cut(rows, args, "inquiries")
        }
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }))
}
