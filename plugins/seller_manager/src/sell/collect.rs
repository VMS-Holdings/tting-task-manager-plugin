//! Fetching orders. Each store has its own place where the last fetch stopped.
use super::Order;
use crate::app::App;
use crate::market::coupang::Coupang;
use crate::market::naver::Naver;
use crate::market::{Shop, Trouble, Why, escaped, text};
use crate::rpc::{Bad, Out, Rpc, told};
use crate::{db, stores, subs};
use chrono::{DateTime, Duration, FixedOffset, Local, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const FIRST_DAYS: i64 = 14;
const RECENT_DAYS: i64 = 7;
const OVERLAP: i64 = 30;
/// A change may be told late, so the last hours are read again now and then.
const DEEP_EVERY: i64 = 6 * 60 * 60;
const EVERY: [(&str, i64); 2] = [("naver", 55), ("coupang", 115)];
const ASK_MAX: usize = 300;
const CONFIRM_MAX: usize = 30;
/// What a product asks its buyers is not read again before this, whatever its orders say.
const ASK_AGAIN: i64 = 10 * 60;
const COUPANG_STATES: [&str; 6] = ["ACCEPT", "INSTRUCT", "DEPARTURE", "DELIVERING", "FINAL_DELIVERY", "NONE_TRACKING"];

fn korea() -> FixedOffset {
    FixedOffset::east_opt(9 * 3600).expect("nine hours is a real offset")
}

/// One line of an order, as either marketplace tells it.
#[derive(Default)]
struct Line {
    key: String,
    order_no: String,
    box_no: String,
    item_no: String,
    product_no: String,
    name: String,
    option: String,
    asked: Asked,
    beside: bool,
    qty: i64,
    amount: i64,
    ship_paid: i64,
    fee: Option<i64>,
    state: &'static str,
    day: String,
    claim: bool,
    receiver: String,
    phone: String,
    zip: String,
    address: String,
    memo: String,
    carrier: String,
    tracking: String,
}

impl Line {
    fn kind(&self) -> String {
        if self.beside && self.option.is_empty() { self.name.clone() } else { self.asked.plain(&self.option) }
    }
}

/// Titles of what a buyer chooses and of what a buyer writes. An order has both in one line: `색상: 빨강 / 각인: 우리집`.
#[derive(Default, Clone, Serialize, Deserialize)]
struct Asked {
    groups: Vec<String>,
    texts: Vec<String>,
}

impl Asked {
    fn of(product: &Value) -> Asked {
        let info = &product["originProduct"]["detailAttribute"]["optionInfo"];
        let named = |k: &str| info[k].as_array().into_iter().flatten().map(|r| text(&r["groupName"])).collect::<Vec<_>>();
        let combined = info["optionCombinationGroupNames"].as_object().into_iter().flatten().map(|(_, v)| text(v));
        Asked { groups: combined.chain(named("optionSimple")).chain(named("standardOptionGroups")).collect(), texts: named("optionCustom") }
    }

    /// Without what the buyer wrote, which may have a slash in it and ends only where the next title begins.
    fn plain(&self, option: &str) -> String {
        self.read(option).0
    }

    fn knows(&self, option: &str) -> bool {
        self.read(option).1
    }

    /// The option without what was written, and whether every title in it is known.
    fn read(&self, option: &str) -> (String, bool) {
        let titled = |titles: &[String], rest: &str| titles.iter().any(|t| !t.is_empty() && rest.strip_prefix(t.as_str()).is_some_and(|r| r.trim_start().starts_with(':')));
        let (mut kept, mut wrote, mut known, mut from) = (vec![], false, true, 0);
        for part in option.split('/') {
            let rest = option[from..].trim_start();
            from += part.len() + 1;
            if titled(&self.texts, rest) {
                wrote = true;
            } else if titled(&self.groups, rest) {
                wrote = false;
            } else if !wrote && part.contains(':') {
                known = false;
            }
            if !wrote {
                kept.push(part);
            }
        }
        (kept.join("/").trim().to_string(), known)
    }
}

/// A number, or Coupang's `{ units, nanos }`.
fn money(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)).or_else(|| text(&v["units"]).parse().ok()).unwrap_or(0)
}

fn day(v: &Value) -> String {
    let t = text(v);
    DateTime::parse_from_rfc3339(&t).map_or_else(|_| t.chars().take(10).collect(), |t| t.with_timezone(&korea()).format("%Y-%m-%d").to_string())
}

fn spaced(parts: &[&Value]) -> String {
    parts.iter().map(|v| text(v)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

fn naver_line(v: &Value) -> Option<Line> {
    let (p, o) = (&v["productOrder"], &v["order"]);
    let (status, claim) = (text(&p["productOrderStatus"]), text(&p["claimStatus"]));
    let state = match status.as_str() {
        "CANCELED" | "CANCELED_BY_NOPAYMENT" | "RETURNED" => "gone",
        "DELIVERED" | "PURCHASE_DECIDED" | "EXCHANGED" => "done",
        "DELIVERING" => "sent",
        "PAYED" if p["placeOrderStatus"] == "OK" => "wait",
        "PAYED" => "new",
        _ => return None,
    };
    let at = &p["shippingAddress"];
    let fees: Vec<i64> = ["paymentCommission", "saleCommission", "channelCommission", "knowledgeShoppingSellingInterlockCommission"].iter().filter(|k| !p[**k].is_null()).map(|k| money(&p[*k]).abs()).collect();
    Some(Line {
        key: text(&p["productOrderId"]),
        order_no: text(&o["orderId"]),
        box_no: text(&p["packageNumber"]),
        product_no: text(&p["productId"]),
        name: text(&p["productName"]),
        option: text(&p["productOption"]),
        beside: p["productClass"] == "추가구성상품",
        qty: p["quantity"].as_i64().unwrap_or(0),
        amount: money(&p["totalPaymentAmount"]),
        ship_paid: money(&p["deliveryFeeAmount"]),
        fee: (!fees.is_empty()).then(|| fees.iter().sum()),
        state,
        day: day(if o["paymentDate"].is_null() { &o["orderDate"] } else { &o["paymentDate"] }),
        claim: claim.ends_with("REQUEST") || claim.contains("COLLECT") || claim.ends_with("CANCELING"),
        receiver: text(&at["name"]),
        phone: text(&at["tel1"]),
        zip: text(&at["zipCode"]),
        address: spaced(&[&at["baseAddress"], &at["detailedAddress"]]),
        memo: text(&p["shippingMemo"]),
        carrier: text(&v["delivery"]["deliveryCompany"]),
        tracking: text(&v["delivery"]["trackingNumber"]),
        ..Line::default()
    })
}

fn coupang_lines(v: &Value) -> Vec<Line> {
    let state = match text(&v["status"]).as_str() {
        "ACCEPT" => "new",
        "INSTRUCT" => "wait",
        "FINAL_DELIVERY" => "done",
        _ => "sent",
    };
    let to = &v["receiver"];
    let phone = [&to["safeNumber"], &to["receiverNumber"]].iter().map(|p| text(p)).find(|p| !p.is_empty()).unwrap_or_default();
    let items = v["orderItems"].as_array().map(Vec::as_slice).unwrap_or_default();
    let one = |(n, i): (usize, &Value)| {
        let gone = i["cancelCount"].as_i64().unwrap_or(0);
        let all = i["shippingCount"].as_i64().unwrap_or(0);
        let qty = (all - gone).max(0);
        let full = money(&i["orderPrice"]) - money(&i["discountPrice"]) + money(&i["coupangDiscount"]);
        Line {
            key: format!("{}-{}", text(&v["shipmentBoxId"]), text(&i["vendorItemId"])),
            order_no: text(&v["orderId"]),
            box_no: text(&v["shipmentBoxId"]),
            item_no: text(&i["vendorItemId"]),
            product_no: text(&i["sellerProductId"]),
            name: text(&i["sellerProductName"]),
            option: text(&i["sellerProductItemName"]),
            asked: Asked::default(),
            beside: false,
            qty,
            // `orderPrice` is for every piece ordered, also ones canceled since.
            amount: if all > 0 { full * qty / all } else { 0 },
            ship_paid: if n == 0 { money(&v["shippingPrice"]) } else { 0 },
            fee: None,
            state: if qty == 0 { "gone" } else { state },
            day: day(if v["paidAt"].is_null() { &v["orderedAt"] } else { &v["paidAt"] }),
            claim: i["holdCountForCancel"].as_i64().unwrap_or(0) > 0,
            receiver: text(&to["name"]),
            phone: phone.clone(),
            zip: text(&to["postCode"]),
            address: spaced(&[&to["addr1"], &to["addr2"]]),
            memo: text(&v["parcelPrintMessage"]),
            carrier: text(&v["deliveryCompanyName"]),
            tracking: text(&v["invoiceNumber"]),
        }
    };
    items.iter().enumerate().map(one).collect()
}

/// What the seller wrote about these products under a store that is no longer connected.
fn rehome(c: &Connection, store: i64, lines: &[Line]) -> Out<()> {
    let sql = "UPDATE OR IGNORE goods SET store_id = ?1 WHERE market_no = ?2 AND store_id NOT IN (SELECT id FROM stores)";
    for no in lines.iter().map(|l| &l.product_no).collect::<HashSet<_>>() {
        c.execute(sql, params![store, no])?;
    }
    Ok(())
}

fn learn_asked(app: &App, n: &Naver<'_>, store: i64, lines: &mut [Line]) -> Out<()> {
    let mut c = app.db()?;
    let now = Utc::now().timestamp();
    let mut found: HashMap<String, (Asked, i64)> = HashMap::new();
    let mut stopped = false;
    for l in lines.iter().filter(|l| !l.beside && !l.option.is_empty()) {
        if !found.contains_key(&l.product_no) {
            let kept = db::one(&c, "SELECT body, read_at FROM asked WHERE store_id = ?1 AND market_no = ?2", params![store, l.product_no], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
            found.insert(l.product_no.clone(), kept.map(|(body, at)| (serde_json::from_str(&body).unwrap_or_default(), at)).unwrap_or_default());
        }
        let Some((asked, read_at)) = found.get_mut(&l.product_no).filter(|(asked, at)| !stopped && !asked.knows(&l.option) && now - at >= ASK_AGAIN) else { continue };
        *read_at = now;
        match n.at_shop(&l.product_no) {
            Ok(v) => *asked = Asked::of(&v),
            // Only this product is refused, not the next.
            Err(t) if t.why == Why::Refused => {}
            Err(_) => {
                stopped = true;
                continue;
            }
        }
        let tx = c.transaction()?;
        tx.execute("INSERT OR REPLACE INTO asked (store_id, market_no, body, read_at) VALUES (?1, ?2, ?3, ?4)", params![store, l.product_no, json!(asked).to_string(), now])?;
        regroup(&tx, store, &l.product_no, asked)?;
        tx.commit()?;
    }
    for l in lines.iter_mut().filter(|l| !l.beside) {
        l.asked = found.get(&l.product_no).map(|f| f.0.clone()).unwrap_or_default();
    }
    Ok(())
}

/// The product as it was made here, if it was.
fn made_here(c: &Connection, store: i64, no: &str) -> Out<Value> {
    let sql = "SELECT p.body FROM listings l JOIN products p ON p.id = l.product_id WHERE l.store_id = ?1 AND ?2 IN (l.shop_no, l.market_no)";
    Ok(db::one(c, sql, params![store, no], |r| r.get::<_, String>(0))?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// The newest the seller wrote themselves, or else what came along from the product.
fn chosen<T: PartialEq + Clone>(newest_first: impl Iterator<Item = T>, blank: &T, ours: &T) -> T {
    let there: Vec<T> = newest_first.filter(|v| v != blank).collect();
    there.iter().find(|v| *v != ours).or(there.first()).unwrap_or(blank).clone()
}

/// Orders read before we knew what was asked made one for each thing a buyer wrote. They become one.
fn regroup(c: &Connection, store: i64, no: &str, asked: &Asked) -> Out<()> {
    let sql = "SELECT id, option, supplier, cost, ship_cost FROM goods WHERE store_id = ?1 AND market_no = ?2 ORDER BY id DESC";
    let rows: Vec<(i64, String, String, [Option<i64>; 2])> = db::all(c, sql, params![store, no], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, [r.get(3)?, r.get(4)?])))?;
    let split: HashSet<String> = rows.iter().map(|r| (asked.plain(&r.1), &r.1)).filter(|(kind, option)| kind != *option).map(|k| k.0).collect();
    let body = if split.is_empty() { Value::Null } else { made_here(c, store, no)? };
    for kind in split {
        let same = || rows.iter().filter(|r| asked.plain(&r.1) == kind);
        let Some(id) = same().find(|r| r.1 == kind).or(same().next()).map(|r| r.0) else { continue };
        let supplier = chosen(same().map(|r| r.2.clone()), &String::new(), &text(&body["source"]["supplier"]));
        let [cost, ship] = [(0, "goods"), (1, "ship")].map(|(at, k)| chosen(same().map(|r| r.3[at]), &None, &body["cost"][k].as_i64()));
        for other in same().map(|r| r.0).filter(|other| *other != id) {
            c.execute("UPDATE orders SET goods_id = ?2 WHERE goods_id = ?1", [other, id])?;
            c.execute("DELETE FROM goods WHERE id = ?1", [other])?;
        }
        c.execute("UPDATE goods SET option = ?2, supplier = ?3, cost = ?4, ship_cost = ?5 WHERE id = ?1", params![id, kind, supplier, cost, ship])?;
    }
    Ok(())
}

/// The thing sold. One made here brings its cost and supplier along.
fn goods(c: &Connection, store: i64, l: &Line) -> Out<i64> {
    let kind = l.kind();
    if let Some(id) = db::one(c, "SELECT id FROM goods WHERE store_id = ?1 AND market_no = ?2 AND option = ?3", params![store, l.product_no, kind], |r| r.get(0))? {
        return Ok(id);
    }
    let body = made_here(c, store, &l.product_no)?;
    let cost = if l.beside { &Value::Null } else { &body["cost"] };
    c.execute(
        "INSERT INTO goods (store_id, market_no, option, name, supplier, cost, ship_cost) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![store, l.product_no, kind, l.name, text(&body["source"]["supplier"]), cost["goods"].as_i64(), cost["ship"].as_i64()],
    )?;
    Ok(c.last_insert_rowid())
}

/// Returns how many orders are new to us and wait for the seller.
fn keep(app: &App, store: i64, market: &str, lines: &[Line]) -> Out<usize> {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let mut fresh = 0;
    for l in lines.iter().filter(|l| !l.key.is_empty()) {
        // The same store with other keys: the order was read before under its old number.
        tx.execute("UPDATE OR IGNORE orders SET store_id = ?1 WHERE market = ?2 AND market_key = ?3 AND store_id NOT IN (SELECT id FROM stores)", params![store, market, l.key])?;
        let (known, of): (Option<String>, Option<i64>) = db::one(&tx, "SELECT state, goods_id FROM orders WHERE store_id = ?1 AND market_key = ?2", params![store, l.key], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default();
        fresh += usize::from(known.is_none() && l.state == "new");
        // An older version took what is sold beside a product for the product.
        let goods = of.filter(|_| !l.beside).map_or_else(|| goods(&tx, store, l), Ok)?;
        // An answer from before we sent it must not take a sent order back.
        let state = match known.as_deref() {
            Some("sent" | "done") if ["new", "wait"].contains(&l.state) => known.as_deref().unwrap_or(l.state),
            Some("wait") if l.state == "new" => "wait",
            _ => l.state,
        };
        tx.execute(
            "INSERT INTO orders (store_id, market, market_key, order_no, box_no, item_no, goods_id, name, option, qty, amount, ship_paid, fee, state, day, claim, receiver, phone, zip, address, memo, carrier, tracking, seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)
             ON CONFLICT (store_id, market_key) DO UPDATE SET qty = excluded.qty, amount = excluded.amount, ship_paid = excluded.ship_paid, fee = coalesce(excluded.fee, fee), state = excluded.state, claim = excluded.claim, goods_id = excluded.goods_id,
               box_no = excluded.box_no, receiver = excluded.receiver, phone = excluded.phone, zip = excluded.zip, address = excluded.address, memo = excluded.memo,
               carrier = CASE WHEN excluded.tracking = '' THEN carrier ELSE excluded.carrier END, tracking = CASE WHEN excluded.tracking = '' THEN tracking ELSE excluded.tracking END, seen_at = excluded.seen_at",
            params![
                store, market, l.key, l.order_no, l.box_no, l.item_no, goods, l.name, l.option, l.qty, l.amount, l.ship_paid, l.fee, state, l.day, l.claim, l.receiver, l.phone, l.zip, l.address, l.memo, l.carrier, l.tracking,
                Utc::now().timestamp()
            ],
        )?;
        if !["new", "wait"].contains(&state) {
            tx.execute("DELETE FROM parcels WHERE order_id = (SELECT id FROM orders WHERE store_id = ?1 AND market_key = ?2)", params![store, l.key])?;
        }
    }
    tx.commit()?;
    Ok(fresh)
}

fn naver_orders(n: &Naver<'_>, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Line>, Trouble> {
    let stamp = |t: DateTime<Utc>| escaped(&t.with_timezone(&korea()).format("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string());
    let mut ids: Vec<String> = vec![];
    let mut seen = HashSet::new();
    let mut start = from;
    while start < to {
        let end = (start + Duration::days(1)).min(to);
        let (mut since, mut more) = (stamp(start), String::new());
        loop {
            let v = n.get(&format!("/v1/pay-order/seller/product-orders/last-changed-statuses?lastChangedFrom={since}&lastChangedTo={}{more}", stamp(end)))?;
            let rows = v["data"]["lastChangeStatuses"].as_array().cloned().unwrap_or_default();
            ids.extend(rows.iter().map(|r| text(&r["productOrderId"])).filter(|id| seen.insert(id.clone())));
            let next = &v["data"]["more"];
            if next["moreSequence"].is_null() || rows.is_empty() {
                break;
            }
            (since, more) = (escaped(&text(&next["moreFrom"])), format!("&moreSequence={}", escaped(&text(&next["moreSequence"]))));
        }
        start = end;
    }
    let mut lines = vec![];
    for part in ids.chunks(ASK_MAX) {
        let v = n.post("/v1/pay-order/seller/product-orders/query", &json!({ "productOrderIds": part, "quantityClaimCompatibility": true }))?;
        lines.extend(v["data"].as_array().into_iter().flatten().filter_map(naver_line));
    }
    Ok(lines)
}

fn coupang_orders(c: &Coupang<'_>, days: i64) -> Result<Vec<Line>, Trouble> {
    let today = Utc::now().with_timezone(&korea()).date_naive();
    let (from, to) = (today - Duration::days(days), today);
    let mut lines = vec![];
    for status in COUPANG_STATES {
        let mut token = String::new();
        loop {
            let query = format!("createdAtFrom={from}%2B09%3A00&createdAtTo={to}%2B09%3A00&status={status}&maxPerPage=50&nextToken={token}");
            let v = c.send("GET", &c.order_path("v5/vendors/{v}/ordersheets"), &query, None)?;
            lines.extend(v["data"].as_array().into_iter().flatten().flat_map(coupang_lines));
            token = escaped(&text(&v["nextToken"]));
            if token.is_empty() {
                break;
            }
        }
    }
    Ok(lines)
}

/// Orders we still think are open but the list left out: canceled, or older than it goes back.
fn coupang_missing(app: &App, c: &Coupang<'_>, store: i64, lines: &[Line]) -> Result<Vec<Line>, Bad> {
    let there: HashSet<&str> = lines.iter().map(|l| l.box_no.as_str()).collect();
    let boxes: HashSet<String> = db::all(&app.db()?, "SELECT box_no FROM orders WHERE store_id = ?1 AND state IN ('new', 'wait')", [store], |r| r.get(0))?.into_iter().collect();
    let mut out = vec![];
    for b in boxes.iter().filter(|b| !there.contains(b.as_str())) {
        match c.send("GET", &c.order_path(&format!("v5/vendors/{{v}}/ordersheets/{}", escaped(b))), "", None) {
            Ok(v) => {
                let data = &v["data"];
                out.extend(data.as_array().map_or_else(|| coupang_lines(data), |a| a.iter().flat_map(coupang_lines).collect()));
            }
            // A canceled order is refused, not shown.
            Err(t) if t.why == Why::Refused && (t.words.contains("취소") || t.words.contains("반품")) => {
                app.db()?.execute("UPDATE orders SET state = 'gone' WHERE store_id = ?1 AND box_no = ?2 AND state IN ('new', 'wait')", params![store, b])?;
            }
            Err(_) => {}
        }
    }
    Ok(out)
}

/// When the orders of a store were last read, or 0.
fn last_read(c: &Connection, id: i64) -> Out<i64> {
    Ok(db::setting(c, &format!("orders.{id}.at"))?.and_then(|t| t.parse().ok()).unwrap_or(0))
}

fn one_store(app: &App, id: i64, forced: bool) -> Result<usize, Bad> {
    let now = Utc::now();
    let (at_key, deep_key) = (format!("orders.{id}.at"), format!("orders.{id}.deep"));
    let c = app.db()?;
    let stamp = |k: &str| -> Out<i64> { Ok(db::setting(&c, k)?.and_then(|t| t.parse().ok()).unwrap_or(0)) };
    let (at, deep_at) = (stamp(&at_key)?, stamp(&deep_key)?);
    let market = stores::one(&c, id)?.market;
    let wait = EVERY.iter().find(|e| e.0 == market).map_or(60, |e| e.1);
    if !forced && now.timestamp() - at < wait {
        return Ok(0);
    }
    let deep = forced || now.timestamp() - deep_at > DEEP_EVERY;
    drop(c);
    let (store, shop) = stores::open(app, id)?;
    let mut lines = match &shop {
        Shop::Naver(n) => {
            let back = if at == 0 { Duration::days(FIRST_DAYS) } else { Duration::seconds(now.timestamp() - at) + if deep { Duration::seconds(DEEP_EVERY) } else { Duration::minutes(OVERLAP) } };
            naver_orders(n, now - back.min(Duration::days(FIRST_DAYS)), now)?
        }
        Shop::Coupang(c) => {
            let mut lines = coupang_orders(c, if deep || at == 0 { FIRST_DAYS } else { 1 })?;
            if deep {
                lines.extend(coupang_missing(app, c, id, &lines)?);
            }
            lines
        }
    };
    rehome(&app.db()?, id, &lines)?;
    if let Shop::Naver(n) = &shop {
        learn_asked(app, n, id, &mut lines)?;
    }
    let fresh = keep(app, id, &store.market, &lines)?;
    let c = app.db()?;
    db::put_setting(&c, &at_key, &now.timestamp().to_string())?;
    if deep {
        db::put_setting(&c, &deep_key, &now.timestamp().to_string())?;
    }
    // The first fetch brings orders the seller already knows about.
    Ok(if at == 0 { 0 } else { fresh })
}

/// How many orders a store got lately. Nothing of them is kept.
pub fn recent(app: &App, args: &Value) -> Rpc {
    told((|| {
        let now = Utc::now();
        let lines = match stores::open(app, args["id"].as_i64().unwrap_or_default())?.1 {
            Shop::Naver(n) => naver_orders(&n, now - Duration::days(RECENT_DAYS), now)?,
            Shop::Coupang(c) => coupang_orders(&c, RECENT_DAYS)?,
        };
        let first = (now - Duration::days(RECENT_DAYS)).with_timezone(&korea()).format("%Y-%m-%d").to_string();
        let orders: HashSet<&str> = lines.iter().filter(|l| l.state != "gone" && l.day >= first).map(|l| l.order_no.as_str()).collect();
        Ok(json!({ "ok": true, "orders": orders.len() }))
    })())
}

/// Reads every store that is due. `quiet`: no screen is open, so new orders are told as a notice.
pub fn run(app: &App, forced: bool, quiet: bool) -> Rpc {
    if !subs::has(app, "sell")? {
        return Ok(Value::Null);
    }
    let Some(_busy) = app.collecting() else { return Ok(Value::Null) };
    let (mut fresh, mut first) = (0, None);
    for store in stores::all(&app.db()?)?.into_iter() {
        if store.state == "wait" && last_read(&app.db()?, store.id)? == 0 {
            continue;
        }
        let trouble = if store.state != "ok" {
            json!({ "code": store.state, "words": "" })
        } else {
            match one_store(app, store.id, forced) {
                Ok(n) => {
                    fresh += n;
                    continue;
                }
                Err(Bad::Theirs(t)) => t.json(),
                Err(Bad::Ours(f)) => {
                    eprintln!("orders: {}", f.1);
                    json!({ "code": "ours", "words": "" })
                }
            }
        };
        first = first.or(Some(json!({ "store": store.id, "trouble": trouble })));
    }
    db::put_setting(&app.db()?, "orders.trouble", &first.unwrap_or_default().to_string())?;
    if quiet && fresh > 0 {
        app.host.tell("notice.orders", json!({ "n": fresh }), "info");
    }
    Ok(Value::Null)
}

pub fn trouble(c: &Connection) -> Out<Value> {
    Ok(db::setting(c, "orders.trouble")?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// Since when every store has been read.
pub fn read_at(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT min(coalesce((SELECT CAST(value AS INTEGER) FROM settings WHERE key = 'orders.' || s.id || '.at'), 0)) FROM stores s WHERE s.state <> 'wait'", [], |r| r.get::<_, Option<i64>>(0))?.flatten().filter(|t| *t > 0))
}

/// Tells the marketplaces these orders are being prepared. Returns the ones each took.
pub fn confirm_orders(app: &App, orders: &[Order]) -> Result<Vec<i64>, Bad> {
    let mut done = vec![];
    let stores: HashSet<i64> = orders.iter().map(|o| o.store_id).collect();
    for id in stores {
        let mine: Vec<&Order> = orders.iter().filter(|o| o.store_id == id && o.state == "new").collect();
        let took: HashSet<String> = match stores::open(app, id)?.1 {
            Shop::Naver(n) => {
                let mut took = HashSet::new();
                for part in mine.chunks(CONFIRM_MAX) {
                    let keys: Vec<&str> = part.iter().map(|o| o.market_key.as_str()).collect();
                    let v = n.post("/v1/pay-order/seller/product-orders/confirm", &json!({ "productOrderIds": keys }))?;
                    let good = v["data"]["successProductOrderInfos"].as_array().into_iter().flatten();
                    // 104443: it was confirmed before.
                    let before = v["data"]["failProductOrderInfos"].as_array().into_iter().flatten().filter(|f| text(&f["code"]) == "104443");
                    took.extend(good.chain(before).map(|i| text(&i["productOrderId"])));
                }
                took
            }
            Shop::Coupang(c) => {
                let mut boxes: Vec<i64> = mine.iter().filter_map(|o| o.box_no.parse().ok()).collect();
                boxes.sort_unstable();
                boxes.dedup();
                let mut took = HashSet::new();
                for part in boxes.chunks(50) {
                    let v = c.send("PATCH", &c.order_path("v4/vendors/{v}/ordersheets/acknowledgement"), "", Some(&json!({ "vendorId": c.vendor, "shipmentBoxIds": part })))?;
                    let good: HashSet<String> = v["data"]["responseList"].as_array().into_iter().flatten().filter(|r| r["succeed"] == true).map(|r| text(&r["shipmentBoxId"])).collect();
                    took.extend(mine.iter().filter(|o| good.contains(&o.box_no)).map(|o| o.market_key.clone()));
                }
                took
            }
        };
        let c = app.db()?;
        for o in mine.iter().filter(|o| took.contains(&o.market_key)) {
            c.execute("UPDATE orders SET state = 'wait' WHERE id = ?1 AND state = 'new'", [o.id])?;
            done.push(o.id);
        }
    }
    Ok(done)
}

pub fn confirm(app: &App, args: &Value) -> Rpc {
    told((|| {
        let orders: Vec<Order> = super::chosen(&app.db()?, args)?.into_iter().filter(|o| !o.claim).collect();
        let done = confirm_orders(app, &orders)?;
        Ok(json!({ "ok": true, "done": done, "left": orders.iter().filter(|o| o.state == "new" && !done.contains(&o.id)).count() }))
    })())
}

pub fn today() -> chrono::NaiveDate {
    Local::now().date_naive()
}
