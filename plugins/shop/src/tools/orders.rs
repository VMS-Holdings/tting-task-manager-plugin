//! Orders, tracking numbers and buying from suppliers.
use super::desk::{Desk, grouped, what};
use super::{Act, Done, Edit, Plan, Say, money, schema, tell, text, texts};
use crate::app::App;
use crate::rpc::{Out, ids, int, must, num, opt, s};
use crate::sell::{Channel, Way};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const ORDER: Edit = Edit {
    name: "edit_shop_order",
    about: "Changes orders and tells the shops about shipments. A file for a shop or a courier is saved on the user's computer and named in `saved_files`.",
    acts: &[
        Act::new("collect", "Reads new orders of the shops joined by API now. Orders of other shops come from a file the user adds in Shop.", &[], &["shop"]),
        Act::new("link", "Joins an order line in step `link` to an option of a product. The same name is joined by itself from then on.", &["id", "sku"], &[]),
        Act::new("way", "Changes the shipping way of lines that have no tracking number yet.", &["ids", "way"], &[]),
        Act::new("track", "Writes tracking numbers here. The shop is not told.", &["lines"], &[]),
        Act::new("send_track", "Tells the shops that the lines were shipped, with the tracking numbers given or already written.", &["lines"], &[]).asks(),
        Act::new("done", "Marks lines on the way as delivered.", &["ids"], &[]),
        Act::new("cancel", "Marks lines that were not shipped as canceled, here only.", &["ids"], &[]).asks(),
        Act::new("courier_file", "Makes the pick-up file for the courier: lines our warehouse ships that have no tracking number.", &[], &["ids"]).asks(),
        Act::new("sent_file", "Makes the shipment file of a shop that is not joined by API again.", &["ids"], &[]).asks(),
    ],
    props: || {
        json!({
            "id": text("The `id` of an order line, from shop_orders, or the order number."), "ids": texts("The `id` of order lines, from shop_orders, or order numbers for all their lines."),
            "shop": text("Name of a shop, from shop_setup."), "sku": text("SKU of the option, from shop_products."), "way": text("Name of a shipping way, from shop_setup."),
            "lines": { "type": "array", "minItems": 1, "maxItems": 200, "items": schema(json!({
                "id": text("The `id` of an order line or an order number."), "track": text("Tracking number."), "courier": text("Name of the courier. Default: the one of the shipping way.") }), &["id"]) },
        })
    },
    plan: order,
};

/// The courier as it is on the list, for a name written a little differently.
fn courier(all: &[String], name: &str) -> String {
    let flat = |x: &str| x.to_lowercase().replace([' ', '-'], "");
    let want = flat(name);
    if let Some(same) = all.iter().find(|x| flat(x) == want) {
        return same.clone();
    }
    let close: Vec<&String> = all.iter().filter(|x| want.chars().count() > 1 && flat(x).starts_with(&want)).collect();
    if let [one] = close[..] { one.clone() } else { name.trim().into() }
}

struct Sent {
    row: Value,
    courier: String,
    track: String,
    /// Written now, not before.
    new: bool,
}

fn way_of<'a>(d: &'a Desk, r: &Value) -> Option<&'a Way> {
    d.ways.iter().map(|w| &w.1).find(|w| r["way_id"] == json!(w.id))
}

/// The lines with the numbers they get. An order number stands for its lines that wait.
fn tracked(app: &Arc<App>, d: &Desk, args: &Value, to_send: bool) -> Out<Vec<Sent>> {
    let couriers = crate::rpc::list(&app.call("base.meta", &json!({}))?, "carriers");
    let mut out: Vec<Sent> = vec![];
    for i in args["lines"].as_array().into_iter().flatten() {
        let id = s(i, "id");
        let all = d.lines(std::slice::from_ref(&id))?;
        let waits: Vec<Value> = all.into_iter().filter(|r| ["bought", "ship"].contains(&s(r, "state").as_str())).collect();
        if waits.is_empty() {
            return Err(tell(format!("Order `{id}` is not waiting for a tracking number. It has to be in step `bought` or `ship`.")));
        }
        for row in waits {
            let track = opt(i, "track").unwrap_or_else(|| s(&row, "track"));
            let own = opt(&row, "carrier").or(way_of(d, &row).map(|w| w.carrier.clone())).unwrap_or_default();
            let courier = opt(i, "courier").map(|x| courier(&couriers, &x)).unwrap_or(own);
            let by_hand = courier == "self" && s(&row, "state") == "ship";
            if track.is_empty() && !(by_hand && to_send) {
                return Err(tell(format!("Order `{}` needs a `track` number.", s(&row, "no"))));
            }
            if courier.is_empty() {
                return Err(tell(format!("Order `{}` needs a `courier`. There are: {}", s(&row, "no"), couriers.join(", "))));
            }
            if out.iter().any(|x| x.row["id"] == row["id"]) {
                return Err(tell(format!("Order `{}` is named twice.", s(&row, "no"))));
            }
            let new = track != s(&row, "track") || courier != s(&row, "carrier");
            out.push(Sent { row, courier, track, new });
        }
    }
    Ok(out)
}

fn write_tracks(app: &Arc<App>, lines: &[(String, String, String)]) -> Out<()> {
    let mut same: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for (id, courier, track) in lines {
        same.entry((courier, track)).or_default().push(id);
    }
    for ((courier, track), ids) in same {
        app.call("sell.track_set", &json!({ "ids": ids, "carrier": courier, "track": track }))?;
    }
    Ok(())
}

fn at(r: &Value) -> String {
    format!("{} · {}", s(r, "no"), what(r))
}

fn shop<'a>(d: &'a Desk, r: &Value) -> Out<&'a Channel> {
    d.shops.iter().find(|x| r["channel_id"] == json!(x.id)).ok_or_else(|| tell(format!("The shop of order `{}` was removed.", s(r, "no"))))
}

fn in_step(rows: &[Value], steps: &[&str], what: &str) -> Out<()> {
    match rows.iter().find(|r| !steps.contains(&s(r, "state").as_str())) {
        Some(r) => Err(tell(format!("Order `{}` is in step `{}`. {what} works in: {}", s(r, "no"), s(r, "state"), steps.join(", ")))),
        None => Ok(()),
    }
}

fn line_ids(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|r| s(r, "id")).collect()
}

fn order(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let rows = d.lines(&ids(args))?;
    let list = line_ids(&rows);
    let by_shop = |rows: &[Value]| grouped(rows.iter().map(|r| (d.shop_name(&s(r, "channel_id")), at(r))).collect());
    let people = || (say.t("card.note"), vec![say.t("card.people")]);
    match act {
        "collect" => {
            let ch = opt(args, "shop").map(|x| d.shop(&x)).transpose()?;
            if let Some(ch) = ch.filter(|ch| !ch.api()) {
                return Err(tell(format!("Orders of {} come from the file of its seller center. The user adds it in Shop, Orders.", ch.name)));
            }
            let ch = ch.map(|ch| ch.id.clone());
            Plan::now(move |app| {
                let r = app.call("sell.collect", &json!({ "channel_id": ch }))?;
                let said = format!("{} new orders.", int(&r, "n"));
                Ok(Done::of(r, said))
            })
        }
        "link" => {
            let row = d.lines(&[must(args, "id")?])?.into_iter().find(|r| r["state"] == "link").ok_or_else(|| tell("The order is joined to a product already."))?;
            let (p, k) = d.sku(&must(args, "sku")?)?;
            let args = json!({ "id": row["id"], "product_id": p.id, "sku_id": k.id });
            Plan::now(move |app| Ok(Done::new("Joined. `n` is how many waiting lines had the same name.", app.call("sell.link", &args)?)))
        }
        "way" => {
            in_step(&rows, &["link", "buy", "ship"], "`way`")?;
            if let Some(r) = rows.iter().find(|r| !s(r, "track").is_empty()) {
                return Err(tell(format!("Order `{}` has a tracking number.", s(r, "no"))));
            }
            let way = d.way(&must(args, "way")?)?.id.clone();
            Plan::now(move |app| {
                app.call("sell.way_set", &json!({ "ids": list, "way_id": way }))?;
                Ok(Done::new("Saved.", json!({ "n": list.len() })))
            })
        }
        "track" => {
            let lines: Vec<_> = tracked(app, &d, args, false)?.into_iter().map(|x| (s(&x.row, "id"), x.courier, x.track)).collect();
            Plan::now(move |app| {
                write_tracks(app, &lines)?;
                Ok(Done::new("Written. `send_track` tells the shops.", json!({ "n": lines.len() })))
            })
        }
        "send_track" => {
            let lines = tracked(app, &d, args, true)?;
            let (mut show, mut files, mut api) = (vec![], BTreeMap::<String, Vec<String>>::new(), false);
            for x in &lines {
                let ch = shop(&d, &x.row)?;
                api |= ch.api();
                let label = if ch.api() { ch.name.clone() } else { say.with("card.by_file", "name", &ch.name) };
                let by = if x.courier == "self" { say.t("carrier.self") } else { x.courier.clone() };
                show.push((label, format!("{} · {}", at(&x.row), format!("{by} {}", x.track).trim())));
                if !ch.api() {
                    files.entry(ch.id.clone()).or_default().push(s(&x.row, "id"));
                }
            }
            let mut rows = grouped(show);
            let notes: Vec<String> = [(api, "card.told"), (!files.is_empty(), "card.file_note")].into_iter().filter(|n| n.0).map(|n| say.t(n.1)).collect();
            rows.push((say.t("card.note"), notes));
            let all: Vec<String> = lines.iter().map(|x| s(&x.row, "id")).collect();
            let new: Vec<_> = lines.into_iter().filter(|x| x.new).map(|x| (s(&x.row, "id"), x.courier, x.track)).collect();
            Plan::ask(say.t("card.track"), rows, move |app| {
                write_tracks(app, &new)?;
                let r = app.call("sell.send", &json!({ "ids": all }))?;
                let n: usize = files.values().map(Vec::len).sum();
                let by_file = "Marked as shipped. The shop is told when the user uploads the saved file.";
                let mut data = json!({ "sent": r["sent"], "failed": r["failed"], "error": r["error"], "skipped": r["skipped"], "running": r["running"] });
                let said = match (api, n) {
                    (true, 0) => "Sent. `failed` and `error` tell what a shop did not take.".to_string(),
                    (true, _) => {
                        data["to_upload"] = json!(n);
                        format!("Sent to the shops joined by API: `failed` and `error` tell what a shop did not take. The other {n}: {by_file}")
                    }
                    _ => {
                        data = json!({ "to_upload": n, "running": r["running"] });
                        by_file.to_string()
                    }
                };
                let mut done = Done::of(data, said);
                if !done.running() {
                    for (ch, ids) in files {
                        let r = app.call("sell.sent_file", &json!({ "channel_id": ch, "ids": ids }))?;
                        done.files.push(s(&r, "file"));
                    }
                }
                Ok(done)
            })
        }
        "done" => {
            in_step(&rows, &["moving"], "`done`")?;
            Plan::now(move |app| Ok(Done::new("Delivered.", app.call("sell.done", &json!({ "ids": list }))?)))
        }
        "cancel" => {
            in_step(&rows, &["link", "buy", "bought", "ship"], "`cancel`")?;
            let mut show = by_shop(&rows);
            show.push((say.t("card.note"), vec![say.t("orders.cancel_text")]));
            Plan::ask(say.t("card.cancel"), show, move |app| {
                app.call("sell.cancel", &json!({ "ids": list }))?;
                Ok(Done::new("Canceled here. The user refunds it in the shop.", json!({ "n": list.len() })))
            })
        }
        "courier_file" => {
            let ours = |r: &Value| {
                let by = opt(r, "carrier").or(way_of(&d, r).map(|w| w.carrier.clone())).unwrap_or_default();
                r["state"] == "ship" && s(r, "track").is_empty() && way_of(&d, r).is_some_and(|w| w.sender == "ours") && by != "self"
            };
            let rows = if rows.is_empty() { crate::sell::order_rows(&d.c, &d.goods, "2000-01-01", &crate::util::today(), None)?.into_iter().filter(ours).collect() } else { rows };
            if let Some(r) = rows.iter().find(|r| !ours(r)) {
                return Err(tell(format!("Order `{}` does not wait for a courier at our warehouse.", s(r, "no"))));
            }
            if rows.is_empty() {
                return Err(tell("No order waits for a courier at our warehouse."));
            }
            let mut show = by_shop(&rows);
            show.push(people());
            let list = line_ids(&rows);
            Plan::ask(say.t("card.courier"), show, move |app| {
                let r = app.call("sell.courier_file", &json!({ "ids": list }))?;
                Ok(Done { files: vec![s(&r, "file")], ..Done::new("The file is made.", json!({ "n": r["n"] })) })
            })
        }
        _ => {
            in_step(&rows, &["moving", "done"], "`sent_file`")?;
            let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for r in &rows {
                let ch = shop(&d, r)?;
                if ch.api() {
                    return Err(tell(format!("{} is joined by API and needs no file.", ch.name)));
                }
                by.entry(ch.id.clone()).or_default().push(s(r, "id"));
            }
            let mut show = by_shop(&rows);
            show.push(people());
            Plan::ask(say.t("card.sent_file"), show, move |app| {
                let mut done = Done::new("The file is made. The user uploads it in the shop.", json!({ "n": list.len() }));
                for (ch, ids) in by {
                    done.files.push(s(&app.call("sell.sent_file", &json!({ "channel_id": ch, "ids": ids }))?, "file"));
                }
                Ok(done)
            })
        }
    }
}

pub const BUY: Edit = Edit {
    name: "edit_shop_buy",
    about: "Changes what is bought from suppliers. Purchases for orders a supplier ships are on the list by themselves.",
    acts: &[
        Act::new("add", "Puts goods for our warehouse on the list of what to buy.", &["items"], &[]),
        Act::new("buy", "Makes the order sheet of each supplier, saved on the user's computer and named in `saved_files`, and marks the purchases as ordered with the prices and the rate of now. The user sends the sheet to the supplier.", &["ids"], &["rate"]).asks(),
        Act::new("arrive", "Adds goods ordered for our warehouse to its stock.", &["ids"], &[]),
        Act::new("drop", "Takes goods for our warehouse off the list again, before they are ordered.", &["ids"], &[]),
    ],
    props: || {
        json!({
            "ids": texts("The `no` of purchases, from shop_buys."), "rate": { "type": "number", "exclusiveMinimum": 0, "description": "What one unit of the supplier's currency cost in the base currency, when it is known. For one supplier. Default: the rate of today." },
            "items": { "type": "array", "minItems": 1, "maxItems": 100, "items": schema(json!({ "sku": text("SKU of the option, from shop_products."), "qty": { "type": "integer", "minimum": 1 } }), &["sku", "qty"]) },
        })
    },
    plan: buy,
};

fn buy(app: &Arc<App>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let d = Desk::open(app)?;
    let rows = d.buys(&ids(args))?;
    let list = line_ids(&rows);
    let state = |want: &str| match rows.iter().find(|r| r["state"] != want) {
        Some(r) => Err(tell(format!("Purchase `{}` is `{}`, not `{want}`.", s(r, "no"), s(r, "state")))),
        None => Ok(()),
    };
    let ours = || match rows.iter().find(|r| !r["line_id"].is_null()) {
        Some(r) => Err(tell(format!("Purchase `{}` goes to the buyer of order {}, not to our warehouse.", s(r, "no"), s(r, "order_no")))),
        None => Ok(()),
    };
    match act {
        "add" => {
            let mut items = vec![];
            for i in args["items"].as_array().into_iter().flatten() {
                let (p, k) = d.sku(&s(i, "sku"))?;
                if d.goods.offer(p).is_none() {
                    return Err(tell(format!("{} has no supplier.", p.no)));
                }
                items.push(json!({ "sku_id": k.id, "qty": i["qty"] }));
            }
            Plan::now(move |app| Ok(Done::new("On the list of what to buy.", app.call("sell.buy_add", &json!({ "items": items }))?)))
        }
        "buy" => {
            state("buy")?;
            let mut groups: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
            for r in &rows {
                let id = opt(r, "supplier_id").ok_or_else(|| tell(format!("Purchase `{}` has no supplier.", s(r, "no"))))?;
                groups.entry(id).or_default().push(r);
            }
            let given = Some(num(args, "rate")).filter(|r| *r > 0.0);
            if given.is_some() && groups.len() > 1 {
                return Err(tell("`rate` goes with one supplier. Order from each supplier by itself."));
            }
            let (mut show, mut work, mut direct) = (vec![], vec![], false);
            for (id, rows) in &groups {
                let v = d.goods.suppliers.get(id).ok_or_else(|| tell("The supplier was removed."))?;
                let rate = given.or(d.goods.fx.rate(&v.cur)).ok_or_else(|| tell(format!("There is no exchange rate for {}. Give `rate`.", v.cur)))?;
                let both = |foreign: f64, base: f64| if v.cur == say.base { say.money(base) } else { format!("{} ({})", money(&say.lang, foreign, &v.cur), say.money(base)) };
                let base = |r: &Value| crate::calc::unit_cost(num(r, "price"), 0.0, num(r, "local"), num(r, "intl"), rate) * num(r, "qty");
                let mut lines: Vec<String> = rows.iter().map(|r| format!("{} · {}", what(r), both(num(r, "foreign"), base(r)))).collect();
                if rows.len() > 1 {
                    // First, so that a long list does not hide it.
                    lines.insert(0, say.with("card.sum", "v", &both(rows.iter().map(|r| num(r, "foreign")).sum(), rows.iter().map(|r| base(r)).sum())));
                }
                direct |= rows.iter().any(|r| !r["line_id"].is_null());
                show.push((v.name.clone(), lines));
                work.push((id.clone(), rate, rows.iter().map(|r| s(r, "id")).collect::<Vec<_>>()));
            }
            show.push((say.t("card.note"), [Some("card.buy_note"), direct.then_some("card.people")].into_iter().flatten().map(|k| say.t(k)).collect()));
            Plan::ask(say.t("card.buy"), show, move |app| {
                let mut done = Done::new("Marked as ordered. The user sends each sheet to its supplier.", json!({}));
                for (id, _, ids) in &work {
                    done.files.push(s(&app.call("sell.buy_sheet", &json!({ "supplier_id": id, "ids": ids }))?, "file"));
                }
                let groups: Vec<Value> = work.iter().map(|(id, rate, ids)| json!({ "supplier_id": id, "rate": rate, "ids": ids })).collect();
                done.data = app.call("sell.buy_done", &json!({ "groups": groups }))?;
                Ok(done)
            })
        }
        "arrive" => {
            state("bought")?;
            ours()?;
            Plan::now(move |app| Ok(Done::new("In stock. `n` is how many pieces.", app.call("sell.stock_in", &json!({ "ids": list }))?)))
        }
        _ => {
            state("buy")?;
            ours()?;
            Plan::now(move |app| {
                app.call("sell.buy_drop", &json!({ "ids": list }))?;
                Ok(Done::new("Off the list.", json!({ "n": list.len() })))
            })
        }
    }
}
