//! Products on sale in each shop.
use super::{Channel, channel, channels, with_shop};
use crate::app::App;
use crate::calc::{self, Pricing};
use crate::db;
use crate::fx::Fx;
use crate::jobs;
use crate::link::shopify::{Draft, DraftVariant, Made, Media};
use crate::mall;
use crate::net::Fail;
use crate::pool::{self, Picture, Pool, Product};
use crate::rpc::{Out, Rpc, ids, must, num, said, user};
use crate::sheet;
use crate::util::{ago, local, new_id, now, today};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

struct Listing {
    id: String,
    product: String,
    channel: String,
    ext_id: String,
    price: f64,
    state: String,
    why: String,
}

fn listing(c: &Connection, id: &str) -> Out<Listing> {
    db::one(c, "SELECT id, product_id, channel_id, ext_id, price, state, why FROM listings WHERE id = ?1", [id], |r| {
        Ok(Listing { id: r.get(0)?, product: r.get(1)?, channel: r.get(2)?, ext_id: r.get(3)?, price: r.get(4)?, state: r.get(5)?, why: r.get(6)? })
    })?
    .ok_or_else(|| user("error.gone"))
}

/// A base-currency amount in the shop's currency, rounded the way that currency is written.
fn in_shop(fx: &Fx, v: f64, cur: &str) -> Option<f64> {
    let v = v / fx.rate(cur)?;
    Some(if ["KRW", "JPY", "VND"].contains(&cur) { v.round() } else { (v * 100.0).round() / 100.0 })
}

/// The price of one option: the product's price, plus what the option adds.
fn option_price(pool: &Pool, p: &Product, sku: &str, price: f64, pricing: &Pricing) -> f64 {
    let extra = match (pool.cost(p, Some(sku)), pool.cost(p, None)) {
        (Some(a), Some(b)) => a - b,
        _ => 0.0,
    };
    if extra > 0.0 { price + calc::round_up(extra * pricing.times, pricing.unit) } else { price }
}

fn html(text: &str) -> String {
    let safe = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    safe.split("\n\n").filter(|p| !p.trim().is_empty()).map(|p| format!("<p>{}</p>", p.trim().replace('\n', "<br>"))).collect()
}

pub fn rows(c: &Connection, pool: &Pool, pricing: &Pricing) -> rusqlite::Result<Vec<Value>> {
    let channels: HashMap<String, Channel> = channels(c)?.into_iter().map(|x| (x.id.clone(), x)).collect();
    let sold: HashMap<(String, String), i64> = db::all(
        c,
        "SELECT o.channel_id, l.product_id, sum(l.qty) FROM order_lines l JOIN orders o ON o.id = l.order_id
         WHERE l.product_id IS NOT NULL AND l.state <> 'cancel' AND o.at >= ?1 GROUP BY 1, 2",
        [ago(chrono::Duration::days(14))],
        |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)),
    )?
    .into_iter()
    .collect();
    let mut off: HashMap<String, Vec<String>> = HashMap::new();
    for (l, sku) in db::all(c, "SELECT listing_id, sku_id FROM listing_skus WHERE is_on = 0", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        off.entry(l).or_default().push(sku);
    }
    let list = db::all(
        c,
        "SELECT l.id, l.product_id, l.channel_id, l.ext_id, l.url, l.price, l.price_by, l.sent_price, l.state, l.in_file, l.why, l.detail, l.sent_at, l.created_at
         FROM listings l JOIN channels c ON c.id = l.channel_id WHERE c.gone = 0 ORDER BY l.created_at DESC, l.id",
        [],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "product_id": r.get::<_, String>(1)?, "channel_id": r.get::<_, String>(2)?, "no": r.get::<_, String>(3)?, "url": r.get::<_, String>(4)?,
                "price": r.get::<_, f64>(5)?, "price_by": r.get::<_, String>(6)?, "sent_price": r.get::<_, Option<f64>>(7)?, "state": r.get::<_, String>(8)?,
                "in_file": r.get::<_, bool>(9)?, "why": r.get::<_, String>(10)?, "detail": r.get::<_, String>(11)?,
                "sent_at": r.get::<_, Option<String>>(12)?.as_deref().map(local), "at": local(&r.get::<_, String>(13)?),
            }))
        },
    )?;
    Ok(list
        .into_iter()
        .filter_map(|mut v| {
            let p = pool.get(v["product_id"].as_str()?)?;
            let ch = channels.get(v["channel_id"].as_str()?)?;
            let price = v["price"].as_f64()?;
            let cost = pool.cost(p, None);
            let left_out = off.get(v["id"].as_str()?).cloned().unwrap_or_default();
            v["cost"] = json!(cost);
            v["calc"] = json!(cost.map(|x| calc::price_for(x, pricing, ch.fee)));
            v["net"] = json!(cost.map(|x| calc::margin(price, x, ch.fee)));
            v["sold"] = json!(sold.get(&(ch.id.clone(), p.id.clone())).copied().unwrap_or(0));
            v["off"] = json!(p.skus.iter().filter(|k| left_out.contains(&k.id)).map(|k| &k.name).collect::<Vec<_>>());
            // Stopped for want of stock, and there is stock again.
            v["back"] = json!(
                (matches!(v["why"].as_str(), Some("out" | "end")) && p.skus.iter().any(|k| buyable(pool, p, &k.id)))
                    || left_out.iter().any(|k| buyable(pool, p, k))
            );
            Some(v)
        })
        .collect())
}

fn buyable(pool: &Pool, p: &Product, sku: &str) -> bool {
    p.skus.iter().find(|k| k.id == sku).is_some_and(|k| !matches!(pool.state(p, k), "out" | "end"))
}

pub fn uploaded_count(c: &Connection) -> rusqlite::Result<i64> {
    db::count(
        c,
        "SELECT count(*) FROM listings l JOIN channels c ON c.id = l.channel_id WHERE c.gone = 0 AND (l.state IN ('wait', 'check') OR l.in_file <> 0)",
        [],
    )
}

fn list_add(app: &Arc<App>, args: &Value) -> Rpc {
    let mut c = app.db()?;
    let pool = Pool::load(&c, app.fx(&c)?)?;
    let pricing = app.pricing(&c)?;
    let tx = c.transaction()?;
    let (mut send, mut file) = (vec![], 0);
    for i in args["items"].as_array().into_iter().flatten() {
        let p = pool.find(&must(i, "product_id")?)?;
        if p.img != "ok" {
            return Err(user("error.image_ask"));
        }
        let ch = channel(&tx, &must(i, "channel_id")?)?;
        let price = num(i, "price");
        if price <= 0.0 {
            return Err(user("error.need_sell"));
        }
        let auto = pool.cost(p, None).is_some_and(|x| (calc::price_for(x, &pricing, ch.fee) - price).abs() < 0.005);
        let id = new_id();
        let n = tx.execute(
            "INSERT INTO listings (id, product_id, channel_id, price, price_by, state, in_file, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'wait', ?6, ?7)
             ON CONFLICT (product_id, channel_id) DO NOTHING",
            (&id, &p.id, &ch.id, price, if auto { "" } else { "hand" }, !ch.api(), now()),
        )?;
        if n == 1 && ch.api() {
            send.push(id);
        } else {
            file += n;
        }
    }
    tx.commit()?;
    drop(c);
    let r = upload(app, &send);
    Ok(json!({ "sent": r.done, "file": file, "failed": r.failed, "error": r.error }))
}

#[derive(Default)]
struct Sent {
    done: usize,
    failed: usize,
    file: usize,
    skipped: usize,
    error: String,
}

impl Sent {
    fn fail(&mut self, f: &Fail) {
        self.failed += 1;
        self.error = said(f.key(), &f.detail());
    }

    fn json(&self) -> Value {
        json!({ "sent": self.done, "failed": self.failed, "file": self.file, "skipped": self.skipped, "error": self.error })
    }
}

/// Sends products to their shops again. One on sale in a shop with an API stays as it is there: what a person changed in the shop
/// cannot be told from what we wrote.
fn send_again(app: &App, list: &[String]) -> Rpc {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let (mut send, mut file, mut skipped, mut back) = (vec![], 0, 0, false);
    for id in list {
        let l = listing(&tx, id)?;
        let api = channel(&tx, &l.channel)?.api();
        if l.state == "off" {
            // Deleted in the shop, or off sale because every supplier ended it. A new one is made only when the shop has none.
            back = true;
            tx.execute("UPDATE listings SET state = 'wait', why = '', detail = '' WHERE id = ?1", [id])?;
            tx.execute("DELETE FROM listing_skus WHERE listing_id = ?1", [id])?;
            if api {
                tx.execute("UPDATE listings SET ext_id = '', url = '' WHERE id = ?1", [id])?;
            }
        }
        if !api {
            file += tx.execute("UPDATE listings SET in_file = 1 WHERE id = ?1", [id])?;
        } else if matches!(l.state.as_str(), "on" | "halt") {
            skipped += 1;
        } else {
            send.push(id.clone());
        }
    }
    tx.commit()?;
    drop(c);
    if back {
        jobs::costs_changed(app)?;
    }
    Ok(Sent { file, skipped, ..upload(app, &send) }.json())
}

/// Makes the products in their shops. An answer that never came leaves the listing at `check`, so it is not made twice.
fn upload(app: &App, list: &[String]) -> Sent {
    let mut r = Sent::default();
    for id in list {
        match upload_one(app, id) {
            Ok(()) => r.done += 1,
            Err(e) => {
                r.failed += 1;
                r.error = e.1;
            }
        }
    }
    r
}

fn upload_one(app: &App, id: &str) -> Out<()> {
    let _hold = app.hold(&format!("listing.{id}")).ok_or_else(|| user("error.busy"))?;
    let c = app.db()?;
    let l = listing(&c, id)?;
    if !matches!(l.state.as_str(), "wait" | "check") {
        return Ok(());
    }
    let ch = channel(&c, &l.channel)?;
    let pool = Pool::load(&c, app.fx(&c)?)?;
    let pricing = app.pricing(&c)?;
    let p = pool.find(&l.product)?;
    if p.img != "ok" {
        return Err(user("error.image_ask"));
    }
    let price = |sku: &str| in_shop(&pool.fx, option_price(&pool, p, sku, l.price, &pricing), &ch.cur).ok_or_else(|| user("error.no_rate"));
    let one = p.skus.len() == 1 && p.skus[0].name.is_empty();
    let draft = Draft {
        code: p.no.clone(),
        title: p.name.clone(),
        html: html(&p.descr),
        category: p.cat.clone(),
        vendor: p.brand.clone(),
        option_name: if one { String::new() } else { app.t("sheet.option", &[]) },
        variants: p
            .skus
            .iter()
            .map(|k| Ok(DraftVariant { sku: k.code.clone(), option: k.name.clone(), price: price(&k.id)?, on: buyable(&pool, p, &k.id) }))
            .collect::<Out<_>>()?,
        media: pool::pictures(app, &c, &p.id)?
            .into_iter()
            .map(|x| match x {
                Picture::Url(u) => Media::Url(u),
                Picture::File { name, mime, bytes } => Media::File { name, mime, bytes },
            })
            .collect(),
    };
    drop(c);
    let made = with_shop(app, &ch, |shop| shop.create(&draft));
    let c = app.db()?;
    match made {
        Ok(m) => {
            put_made(&c, &l, p, &m)?;
            c.execute("UPDATE listings SET sent_price = ?2 WHERE id = ?1", (&l.id, l.price))?;
            Ok(())
        }
        Err(f) => {
            let (state, why) = if f == Fail::Network { ("check", "late") } else { ("wait", "failed") };
            c.execute(
                "UPDATE listings SET state = ?2, why = ?3, detail = ?4, sent_at = ?5 WHERE id = ?1",
                (&l.id, state, why, said(f.key(), &f.detail()), now()),
            )?;
            Err(f.into())
        }
    }
}

fn put_made(c: &Connection, l: &Listing, p: &Product, m: &Made) -> Out<()> {
    c.execute(
        "UPDATE listings SET ext_id = ?2, url = ?3, state = ?4, why = CASE WHEN ?4 = 'halt' THEN 'hand' ELSE '' END, detail = '', sent_at = ?5, in_file = 0 WHERE id = ?1",
        (&l.id, &m.product, &m.admin_url, if m.active { "on" } else { "halt" }, now()),
    )?;
    for v in &m.variants {
        if let Some(k) = p.skus.iter().find(|k| k.code == v.sku) {
            c.execute(
                "INSERT INTO listing_skus (listing_id, sku_id, ext_id, is_on) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (listing_id, sku_id) DO UPDATE SET ext_id = excluded.ext_id, is_on = excluded.is_on",
                (&l.id, &k.id, &v.ext_id, v.on),
            )?;
        }
    }
    if !m.variants.is_empty() {
        let there: Vec<&String> = m.variants.iter().map(|v| &v.ext_id).collect();
        c.execute("DELETE FROM listing_skus WHERE listing_id = ?1 AND ext_id NOT IN (SELECT value FROM json_each(?2))", (&l.id, json!(there).to_string()))?;
    }
    Ok(())
}

/// Looks at the shop again: is the product there, and is it on sale?
fn recheck(app: &App, list: &[String]) -> Rpc {
    let mut r = Sent::default();
    for id in list {
        let c = app.db()?;
        let l = listing(&c, id)?;
        let ch = channel(&c, &l.channel)?;
        if !ch.api() {
            continue;
        }
        let pool = Pool::load(&c, app.fx(&c)?)?;
        let p = pool.find(&l.product)?;
        drop(c);
        let found = with_shop(app, &ch, |shop| if l.ext_id.is_empty() { shop.find(&p.no) } else { shop.read(&l.ext_id) });
        let c = app.db()?;
        match found {
            // The answer to making it never came, so the steps after that are still to be done.
            Ok(Some(_)) if l.ext_id.is_empty() => match upload_one(app, id) {
                Ok(()) => r.done += 1,
                Err(e) => {
                    r.failed += 1;
                    r.error = e.1;
                }
            },
            Ok(Some(m)) => {
                put_made(&c, &l, p, &m)?;
                r.done += 1;
            }
            Ok(None) if l.ext_id.is_empty() => {
                c.execute("UPDATE listings SET state = 'wait', why = '', detail = '', sent_at = NULL WHERE id = ?1", [id])?;
                r.done += 1;
            }
            Ok(None) => {
                c.execute("UPDATE listings SET state = 'off', why = 'gone', detail = '' WHERE id = ?1", [id])?;
                r.done += 1;
            }
            Err(f) => r.fail(&f),
        }
    }
    Ok(r.json())
}

fn price_send(app: &App, list: &[String]) -> Rpc {
    let mut r = Sent::default();
    for id in list {
        let c = app.db()?;
        let l = listing(&c, id)?;
        let ch = channel(&c, &l.channel)?;
        if !ch.api() {
            r.file += c.execute("UPDATE listings SET in_file = CASE WHEN in_file = 2 AND file_price = price THEN 2 ELSE 1 END WHERE id = ?1", [id])?;
            continue;
        }
        if l.ext_id.is_empty() {
            continue;
        }
        let pool = Pool::load(&c, app.fx(&c)?)?;
        let pricing = app.pricing(&c)?;
        let p = pool.find(&l.product)?;
        let variants = db::all(&c, "SELECT sku_id, ext_id FROM listing_skus WHERE listing_id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let prices: Option<Vec<(String, f64)>> = variants
            .into_iter()
            .map(|(sku, ext)| Some((ext, in_shop(&pool.fx, option_price(&pool, p, &sku, l.price, &pricing), &ch.cur)?)))
            .collect();
        let prices = prices.ok_or_else(|| user("error.no_rate"))?;
        drop(c);
        let sent = with_shop(app, &ch, |shop| shop.set_prices(&l.ext_id, &prices));
        let c = app.db()?;
        match sent {
            Ok(()) => {
                c.execute("UPDATE listings SET sent_price = ?2, sent_at = ?3, detail = '' WHERE id = ?1", (id, l.price, now()))?;
                r.done += 1;
            }
            Err(f) => {
                c.execute("UPDATE listings SET detail = ?2 WHERE id = ?1", (id, said(f.key(), &f.detail())))?;
                r.fail(&f);
            }
        }
    }
    Ok(r.json())
}

/// Stops or starts selling. `why`: `hand`, `out` or `end`.
fn turn(app: &App, id: &str, on: bool, why: &str, r: &mut Sent) -> Out<()> {
    let c = app.db()?;
    let l = listing(&c, id)?;
    let ch = channel(&c, &l.channel)?;
    let state = if on { "on" } else if why == "end" { "off" } else { "halt" };
    let pool = Pool::load(&c, app.fx(&c)?)?;
    let p = pool.find(&l.product)?;
    if on && l.state == "off" && !(l.why == "end" && p.skus.iter().any(|k| buyable(&pool, p, &k.id))) {
        return Ok(());
    }
    if on && p.img != "ok" {
        r.failed += 1;
        r.error = "error.image_ask".into();
        return Ok(());
    }
    if ch.api() {
        if l.ext_id.is_empty() {
            return Ok(());
        }
        let mut change: Vec<(String, String, bool)> = vec![];
        if on {
            for (sku, ext, is_on) in db::all(&c, "SELECT sku_id, ext_id, is_on FROM listing_skus WHERE listing_id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?))
            })? {
                let there = buyable(&pool, p, &sku);
                if there != is_on {
                    change.push((sku, ext, there));
                }
            }
        }
        drop(c);
        let sent = with_shop(app, &ch, |shop| {
            if !change.is_empty() {
                let list: Vec<(String, bool)> = change.iter().map(|x| (x.1.clone(), x.2)).collect();
                shop.set_variants_on(&l.ext_id, &list)?;
            }
            shop.set_active(&l.ext_id, on)
        });
        let c = app.db()?;
        if let Err(f) = sent {
            c.execute("UPDATE listings SET detail = ?2 WHERE id = ?1", (id, said(f.key(), &f.detail())))?;
            r.fail(&f);
            return Ok(());
        }
        for (sku, _, there) in change {
            c.execute("UPDATE listing_skus SET is_on = ?3 WHERE listing_id = ?1 AND sku_id = ?2", (id, sku, there))?;
        }
        c.execute(
            "UPDATE listings SET state = ?2, why = ?3, detail = '', sent_at = ?4 WHERE id = ?1",
            (id, state, if on { "" } else { why }, now()),
        )?;
        r.done += 1;
    } else {
        c.execute("UPDATE listings SET state = ?2, why = ?3, detail = '', in_file = 1 WHERE id = ?1", (id, state, if on { "" } else { why }))?;
        if on {
            for k in p.skus.iter().filter(|k| buyable(&pool, p, &k.id)) {
                c.execute("UPDATE listing_skus SET is_on = 1 WHERE listing_id = ?1 AND sku_id = ?2", (id, &k.id))?;
            }
        }
        r.file += 1;
    }
    Ok(())
}

/// Stops selling what no supplier and no warehouse has. Selling again waits for a person.
pub fn halt_sold_out(app: &App) -> Rpc {
    let c = app.db()?;
    let pool = Pool::load(&c, app.fx(&c)?)?;
    let list = db::all(
        &c,
        "SELECT l.id, l.product_id, l.channel_id FROM listings l JOIN channels c ON c.id = l.channel_id WHERE l.state = 'on' AND c.gone = 0 AND c.is_on = 1",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )?;
    drop(c);
    let mut r = Sent::default();
    for (id, product, ch) in list {
        let Some(p) = pool.get(&product) else { continue };
        let states: Vec<&str> = p.skus.iter().map(|k| pool.state(p, k)).collect();
        if states.is_empty() || states.iter().all(|s| matches!(*s, "out" | "end")) {
            let why = if !states.is_empty() && states.iter().all(|s| *s == "end") { "end" } else { "out" };
            turn(app, &id, false, why, &mut r)?;
            continue;
        }
        let c = app.db()?;
        if channel(&c, &ch)?.api() {
            drop(c);
            halt_options(app, &pool, p, &id, &mut r)?;
            continue;
        }
        let mut n = 0;
        for k in p.skus.iter().filter(|k| !buyable(&pool, p, &k.id)) {
            n += c.execute(
                "INSERT INTO listing_skus (listing_id, sku_id, ext_id, is_on) VALUES (?1, ?2, '', 0) ON CONFLICT (listing_id, sku_id) DO UPDATE SET is_on = 0 WHERE is_on = 1",
                (&id, &k.id),
            )?;
        }
        if n > 0 {
            r.file += c.execute("UPDATE listings SET in_file = 1 WHERE id = ?1", [&id])?;
        }
    }
    Ok(json!({ "n": r.done + r.file, "error": r.error }))
}

/// Shows options as sold out in the shop: those nobody has, and those taken off the product here.
fn halt_options(app: &App, pool: &Pool, p: &Product, id: &str, r: &mut Sent) -> Out<()> {
    let c = app.db()?;
    let l = listing(&c, id)?;
    let ch = channel(&c, &l.channel)?;
    let off: Vec<(String, String)> = db::all(&c, "SELECT sku_id, ext_id FROM listing_skus WHERE listing_id = ?1 AND is_on = 1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .into_iter()
        .filter(|(sku, _): &(String, String)| !buyable(pool, p, sku))
        .collect();
    drop(c);
    if off.is_empty() {
        return Ok(());
    }
    let list: Vec<(String, bool)> = off.iter().map(|x| (x.1.clone(), false)).collect();
    let sent = with_shop(app, &ch, |shop| shop.set_variants_on(&l.ext_id, &list));
    let c = app.db()?;
    let detail = match sent {
        Ok(()) => {
            for (sku, _) in &off {
                c.execute("UPDATE listing_skus SET is_on = 0 WHERE listing_id = ?1 AND sku_id = ?2", (id, sku))?;
            }
            r.done += 1;
            String::new()
        }
        Err(f) => {
            r.fail(&f);
            said(f.key(), &f.detail())
        }
    };
    c.execute("UPDATE listings SET detail = ?2 WHERE id = ?1", (id, detail))?;
    Ok(())
}

/// After stock changed. A run that is on may be past the product that changed, so one more waits for it to end.
pub fn settle(app: &App) -> Out<()> {
    let _hold = match app.hold("job.sell.halt") {
        Some(hold) => hold,
        None => {
            let Some(_next) = app.hold("sell.halt.next") else {
                return Ok(());
            };
            loop {
                std::thread::sleep(Duration::from_millis(100));
                if let Some(hold) = app.hold("job.sell.halt") {
                    break hold;
                }
            }
        }
    };
    let c = app.db()?;
    if !jobs::is_on(&c, "sell.halt")? {
        return Ok(());
    }
    drop(c);
    let r = halt_sold_out(app);
    let c = app.db()?;
    match r {
        Ok(v) => jobs::done(&c, "sell.halt", &v, v["error"].as_str().unwrap_or_default())?,
        Err(e) => jobs::done(&c, "sell.halt", &json!({}), &e.1)?,
    }
    Ok(())
}

pub fn settle_later(app: &Arc<App>) {
    let app = app.clone();
    std::thread::spawn(move || settle(&app));
}

/// Follows the calculated price wherever nobody typed one. Shops change only when a person sends it.
pub fn prices(app: &App) -> Out<usize> {
    let c = app.db()?;
    let pool = Pool::load(&c, app.fx(&c)?)?;
    let pricing = app.pricing(&c)?;
    let fees: HashMap<String, f64> = channels(&c)?.into_iter().map(|x| (x.id, x.fee)).collect();
    let mut n = 0;
    for (id, product, ch, price) in db::all(&c, "SELECT id, product_id, channel_id, price FROM listings WHERE price_by = '' AND state <> 'off'", [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, f64>(3)?))
    })? {
        let Some(cost) = pool.get(&product).and_then(|p| pool.cost(p, None)) else { continue };
        let new = calc::price_for(cost, &pricing, fees.get(&ch).copied().unwrap_or(0.0));
        if (new - price).abs() > 0.005 {
            c.execute("UPDATE listings SET price = ?2 WHERE id = ?1", (&id, new))?;
            n += 1;
        }
    }
    Ok(n)
}

/// The shop's own file for new and changed products.
fn goods_file(app: &App, args: &Value) -> Rpc {
    let mut conn = app.db()?;
    // A change made while the file is written would pass for one that is in it.
    let c = conn.transaction()?;
    let ch = channel(&c, &must(args, "channel_id")?)?;
    let only = ids(args);
    let pool = Pool::load(&c, app.fx(&c)?)?;
    let pricing = app.pricing(&c)?;
    let ways = super::ships::ways(&c)?;
    let (mut rows, mut asked) = (vec![], vec![]);
    for (id, product, ext_id, price, state) in db::all(
        &c,
        "SELECT id, product_id, ext_id, price, state FROM listings WHERE channel_id = ?1 AND (in_file <> 0 OR state = 'wait' OR ?2) ORDER BY created_at",
        (&ch.id, !only.is_empty()),
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, f64>(3)?, r.get::<_, String>(4)?)),
    )? {
        if !only.is_empty() && !only.contains(&id) {
            continue;
        }
        let Some(p) = pool.get(&product) else { continue };
        if state == "wait" && p.img != "ok" {
            asked.push(&p.name);
            continue;
        }
        let off = db::all(&c, "SELECT sku_id FROM listing_skus WHERE listing_id = ?1 AND is_on = 0", [&id], |r| r.get::<_, String>(0))?;
        let shop = |v: f64| in_shop(&pool.fx, v, &ch.cur).ok_or_else(|| user("error.no_rate"));
        let base = shop(price)?;
        let stock = |k: &pool::Sku| {
            if !buyable(&pool, p, &k.id) || off.contains(&k.id) { 0 } else { k.stock.max(pool.supplier_stock(p, k).unwrap_or(999)).min(9999) }
        };
        let way = p.way_id.as_ref().and_then(|w| ways.iter().find(|x| x.id == *w)).or(ways.first());
        rows.push((id, price, mall::GoodsRow {
            ext_id,
            code: p.no.clone(),
            name: p.name.clone(),
            html: html(&p.descr),
            price: base,
            stock: p.skus.iter().map(stock).sum(),
            on_sale: matches!(state.as_str(), "wait" | "on" | "check"),
            brand: p.brand.clone(),
            origin: p.origin.clone(),
            images: db::all(&c, "SELECT url FROM images WHERE product_id = ?1 AND url <> '' AND ?2 = 'ok' ORDER BY pos", (&p.id, &p.img), |r| r.get(0))?,
            ship_fee: shop(way.map_or(0.0, |w| w.fee))?,
            options: p
                .skus
                .iter()
                .map(|k| Ok((k.name.clone(), k.code.clone(), shop(option_price(&pool, p, &k.id, price, &pricing))? - base, stock(k))))
                .collect::<Out<_>>()?,
        }));
    }
    if rows.is_empty() {
        return Err(user(if asked.is_empty() { "error.nothing_to_save" } else { "error.image_ask" }));
    }
    let written: Vec<(String, f64)> = rows.iter().map(|r| (r.0.clone(), r.1)).collect();
    let n = rows.len();
    let name = format!("{}_{}_{}.xlsx", app.t("sheet.goods.file", &[]), ch.name, today().replace('-', ""));
    let mut files = vec![];
    // The form for new products has no column for the number of one already there.
    let (new, known): (Vec<_>, Vec<_>) = rows.into_iter().map(|r| r.2).partition(|r| ch.kind == "naver" && r.ext_id.is_empty());
    for part in [new, known].iter().filter(|p| !p.is_empty()) {
        let out = mall::goods_file(&ch.kind, part).told(&ch.kind, "sheet.goods.file", |k| app.t(k, &[]));
        let (path, file) = app.out_file(&name)?;
        sheet::write(&path, &out.sheet, &out.head, &out.rows).map_err(user)?;
        files.push(file);
    }
    for (id, price) in written {
        c.execute("UPDATE listings SET in_file = 2, file_price = ?2 WHERE id = ?1", (id, price))?;
    }
    c.commit()?;
    Ok(json!({ "files": files, "n": n, "asked": asked }))
}

pub fn call(app: &Arc<App>, method: &str, args: &Value) -> Rpc {
    let list = ids(args);
    match method {
        "listings" => {
            let c = app.db()?;
            let pool = Pool::load(&c, app.fx(&c)?)?;
            Ok(json!(rows(&c, &pool, &app.pricing(&c)?)?))
        }
        "list_add" => {
            let args = args.clone();
            app.clone().within(move |app| list_add(app, &args))
        }
        "list_send" => app.clone().within(move |app| send_again(app, &list)),
        "price_set" => {
            let c = app.db()?;
            let price = num(args, "price");
            if price <= 0.0 {
                return Err(user("error.need_sell"));
            }
            c.execute("UPDATE listings SET price = ?2, price_by = 'hand' WHERE id = ?1", (must(args, "id")?, price))?;
            Ok(Value::Null)
        }
        "price_calc" => {
            let c = app.db()?;
            for id in &list {
                c.execute("UPDATE listings SET price_by = '' WHERE id = ?1", [id])?;
            }
            Ok(json!({ "n": prices(app)? }))
        }
        "price_send" => app.clone().within(move |app| price_send(app, &list)),
        "halt" | "resume" => {
            let on = method == "resume";
            app.clone().within(move |app| {
                let mut r = Sent::default();
                for id in &list {
                    let c = app.db()?;
                    let state = listing(&c, id)?.state;
                    drop(c);
                    if (on && matches!(state.as_str(), "halt" | "on" | "off")) || (!on && state == "on") {
                        turn(app, id, on, "hand", &mut r)?;
                    }
                }
                jobs::costs_changed(app)?;
                Ok(r.json())
            })
        }
        "uploaded" => {
            let c = app.db()?;
            for id in &list {
                c.execute(
                    "UPDATE listings SET state = CASE WHEN state = 'wait' THEN 'on' ELSE state END, in_file = CASE WHEN in_file = 1 AND file_price IS NOT NULL THEN 1 ELSE 0 END,
                       sent_price = coalesce(file_price, price), file_price = NULL, sent_at = ?2 WHERE id = ?1
                     AND channel_id IN (SELECT id FROM channels WHERE kind <> 'shopify')",
                    (id, now()),
                )?;
                if let Some(no) = crate::rpc::opt(args, "no") {
                    c.execute("UPDATE listings SET ext_id = ?2 WHERE id = ?1", (id, no))?;
                }
            }
            Ok(Value::Null)
        }
        "recheck" => app.clone().within(move |app| recheck(app, &list)),
        _ => goods_file(app, args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_text_as_safe_paragraphs() {
        assert_eq!(html("첫 줄\n둘째 줄\n\n<b>3</b> & 4"), "<p>첫 줄<br>둘째 줄</p><p>&lt;b&gt;3&lt;/b&gt; &amp; 4</p>");
    }
}
