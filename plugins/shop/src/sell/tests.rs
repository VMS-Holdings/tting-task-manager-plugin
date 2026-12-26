//! What goes wrong between shops, suppliers and us, and what must be right afterwards.
use crate::app::App;
use crate::net::{Body, Mock, Req, Resp, ok};
use crate::rpc::{Rpc, lock};
use crate::util::now;
use crate::{jobs, sheet};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = r#"<html><head><title>x</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"우산",
  "offers":{"@type":"Offer","price":"5000","priceCurrency":"KRW","availability":"https://schema.org/InStock"}}</script></head></html>"#;

/// One Shopify store, Domeggook and one supplier's page.
#[derive(Default)]
struct World {
    /// Operations sent to the store, in order.
    asked: Vec<String>,
    orders: Vec<Value>,
    product: Value,
    published: bool,
    ships: Vec<Value>,
    /// How many are left to ship.
    left: i64,
    /// Done, but the answer is lost.
    lost: HashSet<&'static str>,
    /// Neither done nor answered.
    dead: HashSet<&'static str>,
    /// How long the next questions about parcels take.
    slow: Vec<u64>,
    found: Vec<Value>,
    item: Option<Value>,
    page: Option<&'static str>,
    /// Where 111 is taken off its product while Domeggook answers about it.
    drops: Option<PathBuf>,
}

fn answer(world: &Mutex<World>, req: &Req) -> Resp {
    let status = |status| Resp { status, headers: [("retry-after".to_string(), "0".to_string())].into(), ..Default::default() };
    if req.url.contains("frankfurter") {
        return ok(json!([{ "date": "2026-12-24", "base": "KRW", "quote": "USD", "rate": 0.0008 }]));
    }
    if req.url.contains("access_token") {
        return ok(json!({ "access_token": "key", "expires_in": 86399 }));
    }
    let mut w = lock(world);
    if req.url.contains("getItemList") {
        return ok(json!({ "domeggook": { "header": { "currentPage": 1, "numberOfPages": 1 }, "list": { "item": w.found } } }));
    }
    if req.url.contains("getItemView") {
        if let Some(path) = w.drops.as_ref().filter(|_| req.url.contains("111")) {
            crate::db::open(path).unwrap().execute("DELETE FROM offers WHERE no = '111'", []).unwrap();
        }
        return w.item.as_ref().map_or(status(429), |v| ok(json!({ "domeggook": v })));
    }
    let Some(Body::Json(sent)) = &req.body else {
        return w.page.filter(|_| req.url.contains("shop.example")).map_or(status(404), |p| Resp { status: 200, body: p.into(), ..Default::default() });
    };
    let op = sent["query"].as_str().unwrap().split([' ', '(', '{']).nth(1).unwrap().to_string();
    if op == "Shipments"
        && let Some(ms) = w.slow.pop()
    {
        drop(w);
        std::thread::sleep(Duration::from_millis(ms));
        w = lock(world);
    }
    w.asked.push(op.clone());
    if w.dead.contains(op.as_str()) {
        return Resp::default();
    }
    let fine = |root: &str| json!({ root: { "userErrors": [] } });
    let vars = &sent["variables"];
    let data = match op.as_str() {
        "About" => json!({ "shop": { "name": "Our store", "currencyCode": "KRW" }, "currentAppInstallation": { "accessScopes": [] } }),
        "Find" | "Read" => json!({ "product": w.product }),
        "Define" => fine("metafieldDefinitionCreate"),
        "Make" => {
            let made: Vec<Value> = vars["input"]["variants"].as_array().unwrap().iter().map(|v| json!({
                "id": format!("v-{}", v["sku"].as_str().unwrap()), "sku": v["sku"], "price": v["price"], "inventoryPolicy": "DENY", "inventoryQuantity": 0,
                "inventoryItem": { "tracked": v["inventoryItem"]["tracked"] } })).collect();
            w.product = json!({ "id": "gid://shopify/Product/9", "status": "ACTIVE", "variants": { "pageInfo": { "hasNextPage": false }, "nodes": made } });
            json!({ "productSet": { "userErrors": [], "product": w.product } })
        }
        "Publications" => json!({ "publications": { "nodes": [{ "id": "web", "supportsFuturePublishing": true, "catalog": { "title": "Online Store" } }] } }),
        "Publish" => {
            w.published = true;
            fine("publishablePublish")
        }
        "Status" => {
            w.product["status"] = vars["product"]["status"].clone();
            fine("productUpdate")
        }
        "Change" => {
            let mut wrong = vec![];
            for v in vars["variants"].as_array().unwrap() {
                let Some(held) = w.product["variants"]["nodes"].as_array_mut().unwrap().iter_mut().find(|h| h["id"] == v["id"]) else {
                    wrong.push(json!({ "field": ["variants"], "message": "Variant does not exist" }));
                    continue;
                };
                if v["price"].is_string() {
                    held["price"] = v["price"].clone();
                }
                if v["inventoryItem"].is_object() {
                    held["inventoryItem"]["tracked"] = v["inventoryItem"]["tracked"].clone();
                }
            }
            json!({ "productVariantsBulkUpdate": { "userErrors": wrong } })
        }
        "Stock" => json!({ "nodes": [] }),
        "Empty" => fine("inventorySetQuantities"),
        "Orders" => json!({ "orders": { "pageInfo": { "hasNextPage": false }, "edges": w.orders } }),
        "Shipments" => json!({ "order": { "fulfillments": w.ships } }),
        "Open" => json!({ "order": { "fulfillmentOrders": { "pageInfo": { "hasNextPage": false }, "nodes": [
            { "id": "f1", "status": "OPEN", "assignedLocation": { "location": { "id": "seoul" } },
              "lineItems": { "pageInfo": { "hasNextPage": false }, "nodes": [{ "id": "fl1", "remainingQuantity": w.left, "lineItem": { "id": "l-1001" } }] } } ] } } }),
        "Fulfill" => {
            let sent = parcel(std::mem::take(&mut w.left), &vars["fulfillment"]["trackingInfo"]);
            w.ships.push(sent);
            fine("fulfillmentCreate")
        }
        other => panic!("unexpected {other}"),
    };
    if w.lost.contains(op.as_str()) { Resp::default() } else { ok(json!({ "data": data })) }
}

fn parcel(qty: i64, track: &Value) -> Value {
    json!({ "id": "ff", "status": "SUCCESS", "displayStatus": "FULFILLED", "trackingInfo": [{ "company": track["company"], "number": track["number"] }],
        "fulfillmentLineItems": { "pageInfo": { "hasNextPage": false }, "nodes": [{ "quantity": qty, "lineItem": { "id": "l-1001" } }] } })
}

fn order(no: &str, sku: &Value, qty: i64) -> Value {
    json!({ "cursor": no, "node": {
        "id": format!("o-{no}"), "name": format!("#{no}"), "createdAt": now(), "updatedAt": now(), "cancelledAt": null, "displayFinancialStatus": "PAID", "currencyCode": "KRW",
        "note": "", "email": "jiwoo@example.com", "phone": null, "customer": { "id": "customer-1", "firstName": "지우", "lastName": "한" }, "billingAddress": null,
        "shippingAddress": { "firstName": "지우", "lastName": "한", "name": "한지우", "phone": "010-0000-1234", "company": null, "address1": "월드컵로 12", "address2": "101호",
            "city": "마포구", "province": "서울", "country": "South Korea", "countryCodeV2": "KR", "zip": "04001" },
        "lineItems": { "pageInfo": { "hasNextPage": false }, "nodes": [{ "id": format!("l-{no}"), "title": "우산", "variantTitle": "네이비", "sku": sku, "quantity": qty, "currentQuantity": qty,
            "unfulfilledQuantity": qty, "product": null, "variant": null, "originalTotalSet": { "shopMoney": { "amount": (14200 * qty).to_string() } }, "discountAllocations": [] }] },
        "fulfillments": [] } })
}

/// A Domeggook item with these options: name and stock.
fn item(options: &[(&str, i64)]) -> Value {
    let data: serde_json::Map<String, Value> = options.iter().enumerate().map(|(n, (name, qty))| (format!("{n:02}"), json!({ "name": name, "dom": 1, "domPrice": 0, "qty": qty, "hid": 0 }))).collect();
    json!({ "basis": { "no": 111, "title": "우산", "status": "판매중" }, "price": { "dome": "3000" }, "qty": { "domeMoq": 10, "domeUnit": 10, "inventory": 12 }, "channel": { "dome": "true" },
        "thumb": { "original": "https://cdn1.domeggook.com/a.jpg" }, "desc": { "license": { "usable": "true" }, "contents": { "item": "<img src='https://cdn1.domeggook.com/b.jpg'>" } },
        "deli": { "pay": "선결제", "dome": { "type": "고정배송비", "fee": 2500 } }, "seller": { "nick": "판매자" }, "selectOpt": json!({ "type": "combination", "data": data }).to_string() })
}

struct Day {
    app: Arc<App>,
    world: Arc<Mutex<World>>,
}

impl Day {
    fn start() -> Self {
        let world = Arc::new(Mutex::new(World { left: 9, page: Some(PAGE), ..Default::default() }));
        let w = world.clone();
        let app = App::test(Box::new(Mock::new(move |r: &Req| answer(&w, r))));
        let d = Day { app, world };
        d.call("base.fx_read", json!({}));
        d
    }

    /// The desktop app answers everything with this.
    fn desk(&self, value: Value) {
        let app = Arc::downgrade(&self.app);
        std::thread::spawn(move || {
            while let Some(app) = app.upgrade() {
                (1..400).for_each(|n| app.host.deliver(json!({ "id": format!("p:{n}"), "result": { "value": value } })));
                drop(app);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.app.call(name, &args).unwrap_or_else(|e| panic!("{name}: {}", e.1))
    }

    fn fails(&self, name: &str, args: Value) -> String {
        self.app.call(name, &args).unwrap_err().1
    }

    fn sql(&self, text: &str) {
        self.app.db().unwrap().execute_batch(text).unwrap();
    }

    fn supplier(&self, way: &str, send: &str) -> String {
        self.call("pool.supplier_save", json!({ "name": format!("{way} {send}"), "cur": "KRW", "way": way, "send": send, "how": "sheet" }))["id"].as_str().unwrap().into()
    }

    /// Options are `(name, our stock, the supplier's)`.
    fn product(&self, name: &str, supplier: &str, options: &[(&str, i64, Value)], offer: Value) -> Value {
        let mut buy = json!({ "supplier_id": supplier, "price": 5200, "moq": 1 });
        offer.as_object().into_iter().flatten().for_each(|(k, v)| buy[k] = v.clone());
        let skus: Vec<Value> = options.iter().map(|(name, stock, there)| json!({ "name": name, "key": name, "extra": 0, "stock": stock, "there": there })).collect();
        self.held(&self.call("pool.save", json!({ "name": name, "descr": "가볍다", "img": "ok", "offer": buy, "skus": skus }))["id"])
    }

    fn held(&self, id: &Value) -> Value {
        self.call("pool.products", json!({})).as_array().unwrap().iter().find(|p| p["id"] == *id).unwrap().clone()
    }

    /// Saves a product as its form does: only what was changed.
    fn edit(&self, p: &Value, change: Value) {
        let skus: Vec<Value> = p["skus"].as_array().unwrap().iter().map(|k| json!({ "id": k["id"], "code": k["code"], "name": k["name"] })).collect();
        let mut args = json!({ "id": p["id"], "offer": { "id": p["offers"][0]["id"] }, "skus": skus });
        change.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        self.call("pool.save", args);
    }

    fn shopify(&self, id: &str) -> Value {
        self.sql(&format!("INSERT INTO channels (id, kind, name, currency, fee, is_on, config, pos) VALUES ('{id}', 'shopify', '{id}', 'KRW', 3, 1, '{{\"store\":\"our-store.myshopify.com\",\"client_id\":\"x\"}}', 1)"));
        lock(&self.app.tokens).insert(id.into(), ("key".into(), Instant::now() + Duration::from_secs(600)));
        json!(id)
    }

    fn by_file(&self, kind: &str, cur: &str) -> Value {
        self.call("base.channel_save", json!({ "kind": kind, "name": kind, "currency": cur, "values": {} }))["id"].clone()
    }

    fn list(&self, p: &Value, shop: &Value) -> Value {
        self.call("sell.list_add", json!({ "items": [{ "product_id": p["id"], "channel_id": shop, "price": 14200 }] }));
        self.listing()["id"].clone()
    }

    fn listing(&self) -> Value {
        self.call("sell.listings", json!({}))[0].clone()
    }

    /// The job that halts what is sold out, after any run already on.
    fn halt(&self) -> Rpc {
        loop {
            match jobs::run(&self.app, "sell.halt") {
                Err(e) if e.1 == "error.busy" => std::thread::sleep(Duration::from_millis(5)),
                r => return r,
            }
        }
    }

    fn collect(&self, orders: Vec<Value>) {
        lock(&self.world).orders = orders;
        self.call("sell.collect", json!({}));
    }

    fn lines(&self) -> Vec<Value> {
        self.call("sell.orders", json!({ "from": "2000-01-01" })).as_array().unwrap().clone()
    }

    fn buys(&self) -> Vec<Value> {
        self.call("sell.buys", json!({})).as_array().unwrap().clone()
    }

    fn buy(&self, supplier: &str) {
        let ids: Vec<Value> = self.buys().iter().map(|b| b["id"].clone()).collect();
        self.call("sell.buy_done", json!({ "groups": [{ "supplier_id": supplier, "rate": 1, "ids": ids }] }));
    }

    fn file(&self, text: &str) -> String {
        let path = self.app.data().join("in.csv");
        std::fs::write(&path, text).unwrap();
        path.to_str().unwrap().into()
    }

    fn stock(&self, p: &Value) -> Value {
        self.held(&p["id"])["skus"][0]["stock"].clone()
    }
}

/// One field of every row.
fn all<'a>(rows: impl IntoIterator<Item = &'a Value>, key: &str) -> Vec<Value> {
    rows.into_iter().map(|r| r[key].clone()).collect()
}

const CJ: &str = "CJ대한통운";

#[test]
fn a_lost_answer_ends_on_sale_at_the_price_of_now() {
    for (step, done, again) in [("Make", true, "sell.recheck"), ("Publish", false, "sell.list_send")] {
        let d = Day::start();
        let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 0, Value::Null)], json!({}));
        let shop = d.shopify("shop");
        let step_of = |w: &mut World| { if done { w.lost.insert(step) } else { w.dead.insert(step) } };
        step_of(&mut lock(&d.world));
        let id = d.list(&p, &shop);
        assert_eq!(d.listing()["state"], "check");
        { let mut w = lock(&d.world); w.lost.clear(); w.dead.clear(); }
        d.call("sell.price_set", json!({ "id": id, "price": 19900 }));
        d.call(again, json!({ "ids": [id] }));
        let l = d.listing();
        assert_eq!((&l["state"], &l["sent_price"]), (&json!("on"), &json!(19900.0)), "{again}");
        let w = lock(&d.world);
        assert!(w.published, "{again}");
        assert_eq!(w.product["variants"]["nodes"][0]["price"].as_str().unwrap().parse::<f64>().unwrap(), 19900.0, "{again}");
        assert_eq!(w.asked.iter().filter(|a| *a == "Make").count(), 1);
    }
}

#[test]
fn images_in_doubt_stay_out_of_every_shop() {
    let d = Day::start();
    let file = d.supplier("file", "direct");
    let p = d.product("우산", &file, &[("", 0, Value::Null)], json!({}));
    let (shop, naver) = (d.shopify("shop"), d.by_file("naver", "KRW"));
    lock(&d.world).dead.insert("Make");
    d.list(&p, &shop);
    d.list(&p, &naver);
    lock(&d.world).dead.clear();
    d.edit(&p, json!({ "img": "no" }));
    let ids = all(d.call("sell.listings", json!({})).as_array().unwrap(), "id");
    let r = d.call("sell.list_send", json!({ "ids": ids }));
    assert_eq!((&r["sent"], &r["error"]), (&json!(0), &json!("error.image_ask")));
    assert_eq!(lock(&d.world).product, Value::Null);
    assert_eq!(d.fails("sell.goods_file", json!({ "channel_id": naver })), "error.image_ask");
    // One taken off sale waits for a yes too.
    d.edit(&p, json!({ "img": "ok" }));
    d.call("sell.list_send", json!({ "ids": ids }));
    d.call("sell.halt", json!({ "ids": ids }));
    d.edit(&p, json!({ "img": "ask" }));
    assert_eq!(d.call("sell.resume", json!({ "ids": ids }))["error"], "error.image_ask");
    assert_eq!(lock(&d.world).product["status"], "DRAFT");

    // Someone said yes to one picture, and then the supplier put up another.
    d.sql(&format!("INSERT INTO sources (id, kind, name, supplier_id, config, every, created_at) VALUES ('s', 'file', 's', '{file}', '{{}}', 'hand', '{}')", now()));
    let read = |url: &str| d.call("collect.source_file", json!({ "id": "s", "path": d.file(&format!("상품명,상품번호,구매가,이미지\n양말,A1,5000,https://example.com/{url}.jpg\n")) }));
    read("ours");
    let find = d.call("collect.finds", json!({}))[0]["id"].clone();
    d.call("collect.find_image", json!({ "ids": [find] }));
    read("ours");
    assert_eq!(d.call("collect.finds", json!({}))[0]["img"], "ok");
    read("another");
    let kept = d.call("collect.find_keep", json!({ "ids": [find] }));
    assert_eq!(d.held(&kept["products"][0])["img"], "ask");
}

#[test]
fn an_option_nobody_has_is_not_sold() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("빨강", 0, json!(5)), ("파랑", 0, json!(0)), ("초록", 0, json!(5)), ("노랑", 0, json!(5))], json!({}));
    let shop = d.shopify("shop");
    d.list(&p, &shop);
    let shut = || all(lock(&d.world).product["variants"]["nodes"].as_array().unwrap().iter().map(|v| &v["inventoryItem"]), "tracked");
    assert_eq!(shut(), [false, true, false, false]);

    lock(&d.world).dead.insert("Change");
    d.sql("UPDATE offer_skus SET stock = 0 WHERE key = '초록'");
    assert_eq!(d.halt().unwrap()["error"], "error.network");
    assert_eq!((&d.listing()["state"], &d.listing()["detail"]), (&json!("on"), &json!("error.network")));
    lock(&d.world).dead.clear();
    d.halt().unwrap();
    assert_eq!((shut(), &d.listing()["detail"]), (vec![json!(false), json!(true), json!(true), json!(false)], &json!("")));

    // An option taken off the product here.
    d.edit(&p, json!({ "skus": [p["skus"][0], p["skus"][1], p["skus"][2]] }));
    d.halt().unwrap();
    assert_eq!(shut(), [false, true, true, true]);
}

#[test]
fn stock_that_runs_out_during_a_run_is_seen_by_the_next() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 0, Value::Null)], json!({}));
    let shop = d.shopify("shop");
    d.list(&p, &shop);
    let run = loop {
        if let Some(hold) = d.app.hold("job.sell.halt") { break hold }
    };
    std::thread::scope(|s| {
        s.spawn(|| super::listings::settle(&d.app).unwrap());
        std::thread::sleep(Duration::from_millis(50));
        d.sql("UPDATE offers SET state = 'out'");
        drop(run);
    });
    assert_eq!(d.listing()["state"], "halt");
}

#[test]
fn a_file_says_what_was_in_it() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("빨강", 0, json!(5)), ("파랑", 0, json!(5))], json!({}));
    let shop = d.by_file("sheet", "USD");
    let id = d.list(&p, &shop);
    let ids = json!({ "ids": [id] });
    let save = || {
        let r = d.call("sell.goods_file", json!({ "channel_id": shop }));
        let t = sheet::read(&d.app.data().join(r["files"][0].as_str().unwrap()), None).unwrap();
        t.head.into_iter().zip(t.rows.into_iter().next().unwrap()).collect::<Vec<_>>()
    };
    let first = save();
    assert!(first.iter().any(|x| x.1.to_string().contains("2.4")), "{first:?}");

    d.call("sell.price_set", json!({ "id": id, "price": 15000 }));
    d.call("sell.uploaded", ids.clone());
    let l = d.listing();
    assert_eq!((&l["state"], &l["sent_price"], &l["price"]), (&json!("on"), &json!(14200.0), &json!(15000.0)));

    d.sql("UPDATE offer_skus SET stock = 0 WHERE key = '파랑'");
    d.halt().unwrap();
    let l = d.listing();
    assert_eq!((&l["in_file"], &l["off"]), (&json!(true), &json!(["파랑"])));
    save();
    // The rest sells out while that file is being uploaded.
    d.sql("UPDATE offer_skus SET stock = 0");
    d.halt().unwrap();
    d.call("sell.uploaded", ids.clone());
    let l = d.listing();
    assert_eq!((&l["state"], &l["in_file"]), (&json!("halt"), &json!(true)));
    save();
    d.call("sell.uploaded", ids);
    assert_eq!((&d.listing()["state"], &d.listing()["in_file"]), (&json!("halt"), &json!(false)));
}

#[test]
fn a_page_missing_once_is_not_the_end() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("page", "direct"), &[("", 0, Value::Null)], json!({ "url": "https://shop.example/p/1", "moq": 10 }));
    let shop = d.shopify("shop");
    let id = d.list(&p, &shop);
    let offer = || d.held(&p["id"])["offers"][0].clone();
    let read = || { d.call("pool.reread", json!({ "ids": [p["id"]] })); d.halt().unwrap(); (offer()["state"].clone(), d.listing()["state"].clone()) };
    // The page says nothing about a smallest quantity.
    assert_eq!((read(), &offer()["moq"]), ((json!("ok"), json!("on")), &json!(10)));
    lock(&d.world).page = None;
    assert_eq!(read(), (json!("ok"), json!("on")));
    assert_eq!(read(), (json!("ended"), json!("off")));
    lock(&d.world).page = Some(PAGE);
    assert_eq!(read(), (json!("ok"), json!("off")));
    d.call("sell.resume", json!({ "ids": [id] }));
    assert_eq!((&d.listing()["state"], &lock(&d.world).product["status"]), (&json!("on"), &json!("ACTIVE")));
}

#[test]
fn what_was_changed_in_the_shop_stays() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("빨강", 0, Value::Null), ("파랑", 0, Value::Null)], json!({}));
    let shop = d.shopify("shop");
    let id = d.list(&p, &shop);
    d.edit(&p, json!({ "name": "고친 이름" }));
    d.halt().unwrap();
    lock(&d.world).asked.clear();
    let r = d.call("sell.list_send", json!({ "ids": [id] }));
    assert_eq!((&r["sent"], &r["skipped"]), (&json!(0), &json!(1)));
    assert!(lock(&d.world).asked.is_empty());

    // An option deleted in the shop is not asked for again.
    lock(&d.world).product["variants"]["nodes"].as_array_mut().unwrap().pop();
    d.call("sell.recheck", json!({ "ids": [id] }));
    d.call("sell.price_set", json!({ "id": id, "price": 15000 }));
    let r = d.call("sell.price_send", json!({ "ids": [id] }));
    assert_eq!((&r["sent"], &r["failed"]), (&json!(1), &json!(0)));

    // The whole product deleted there is made anew when someone asks for it.
    lock(&d.world).product = Value::Null;
    d.call("sell.recheck", json!({ "ids": [id] }));
    assert_eq!((&d.listing()["state"], &d.listing()["why"]), (&json!("off"), &json!("gone")));
    d.call("sell.list_send", json!({ "ids": [id] }));
    assert_eq!((&d.listing()["state"], &lock(&d.world).product["status"]), (&json!("on"), &json!("ACTIVE")));
}

#[test]
fn a_couriers_file_fills_only_what_left_our_warehouse() {
    let d = Day::start();
    let (ours, direct) = (d.supplier("hand", "ours"), d.supplier("hand", "direct"));
    let p = d.product("우산", &ours, &[("", 9, Value::Null)], json!({}));
    let q = d.product("양말", &direct, &[("", 0, Value::Null)], json!({}));
    let two = |no: &str| {
        let (mut a, b) = (order(no, &p["skus"][0]["code"], 1), order(&format!("{no}-2"), &q["skus"][0]["code"], 1));
        a["node"]["lineItems"]["nodes"].as_array_mut().unwrap().push(b["node"]["lineItems"]["nodes"][0].clone());
        a
    };
    d.shopify("one");
    d.collect(vec![two("1001")]);
    d.buy(&direct);
    let read = |row: &str| d.call("sell.invoice_file", json!({ "path": d.file(&format!("주문번호,택배사,송장번호\n{row}\n")) }));
    read(&format!("#1001,{CJ},680000000012"));
    let tracks = |name: &str| all(d.lines().iter().filter(|l| l["name"] == name), "track");
    assert_eq!((tracks("우산"), tracks("양말")), (vec![json!("680000000012")], vec![json!("")]));
    assert_eq!(d.buys()[0]["state"], "bought");

    // The same number in two shops says nothing about whose parcel it is.
    d.shopify("two");
    d.collect(vec![two("1001"), two("1002")]);
    let r = read(&format!("#1002,{CJ},680000000099"));
    assert_eq!((&r["n"], &r["missed"]), (&json!(0), &json!(1)), "{r}");
    assert!(!tracks("우산").contains(&json!("680000000099")));
}

#[test]
fn a_parcel_leaves_our_shelf_once() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "ours"), &[("", 5, Value::Null)], json!({}));
    let code = &p["skus"][0]["code"];
    let shop = d.shopify("shop");
    d.list(&p, &shop);
    d.sql("UPDATE offers SET state = 'out'");
    d.collect(vec![order("1001", code, 2)]);
    let id = d.lines()[0]["id"].clone();
    d.call("sell.track_set", json!({ "ids": [id], "carrier": CJ, "track": "680000000012" }));
    { let mut w = lock(&d.world); w.left = 2; w.slow = vec![300, 100]; }
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| d.call("sell.send", json!({ "ids": [id] })));
        }
    });
    assert_eq!((lock(&d.world).ships.len(), d.stock(&p)), (1, json!(3)));

    // This one is sent in the shop itself, and only the orders read later say so.
    let mut o = order("1002", code, 3);
    d.collect(vec![o.clone()]);
    let mut sent = parcel(3, &json!({ "company": CJ, "number": "680000000013" }));
    sent["fulfillmentLineItems"]["nodes"][0]["lineItem"]["id"] = json!("l-1002");
    o["node"]["fulfillments"] = json!([sent]);
    o["node"]["lineItems"]["nodes"][0]["unfulfilledQuantity"] = json!(0);
    for _ in 0..2 {
        d.collect(vec![o.clone()]);
        assert_eq!((all(&d.lines(), "state"), d.stock(&p)), (vec![json!("moving"), json!("moving")], json!(0)));
    }
    let halted = (0..500).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        d.listing()["state"] == "halt"
    });
    assert!(halted, "those were the last ones");
}

#[test]
fn one_piece_is_not_promised_three_times() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 1, Value::Null)], json!({}));
    let q = d.product("양말", &d.supplier("hand", "ours"), &[("", 1, Value::Null)], json!({}));
    d.shopify("shop");
    d.collect(["1001", "1002", "1003"].map(|no| order(no, &p["skus"][0]["code"], 1)).into());
    let mut states: Vec<_> = all(&d.lines(), "state").iter().map(|s| s.as_str().unwrap().to_string()).collect();
    states.sort();
    assert_eq!((states, d.buys().len()), (vec!["buy".to_string(), "buy".into(), "ship".into()], 2));

    // What our warehouse lacks is put on the list of things to buy, and taken off when it is there.
    d.collect(["2001", "2002", "2003"].map(|no| order(no, &q["skus"][0]["code"], 1)).into());
    let short = || all(d.buys().iter().filter(|b| b["name"] == "양말"), "qty");
    assert_eq!(short(), [2]);
    d.call("pool.stock_set", json!({ "sku_id": q["skus"][0]["id"], "n": 2 }));
    assert_eq!(short(), [1]);
    d.call("pool.stock_set", json!({ "sku_id": q["skus"][0]["id"], "n": 3 }));
    assert_eq!(short(), Vec::<Value>::new());
}

#[test]
fn an_order_changed_in_the_shop_is_followed() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 0, Value::Null)], json!({}));
    let v = p["offers"][0]["supplier_id"].as_str().unwrap();
    d.shopify("shop");
    let mut o = order("1001", &p["skus"][0]["code"], 3);
    d.collect(vec![o.clone()]);
    { let l = &mut o["node"]["lineItems"]["nodes"][0]; l["currentQuantity"] = json!(1); l["unfulfilledQuantity"] = json!(1); }
    d.collect(vec![o]);
    assert_eq!((&d.lines()[0]["qty"], &d.lines()[0]["amount"], &d.buys()[0]["qty"]), (&json!(1), &json!(14200.0), &json!(1)));

    // A number typed for a purchase and cleared again: the goods are still on order.
    d.buy(v);
    let buy = d.buys()[0]["id"].clone();
    d.call("sell.track", json!({ "id": buy, "carrier": CJ, "track": "680000000012" }));
    d.call("sell.track_set", json!({ "ids": [d.lines()[0]["id"]], "carrier": CJ, "track": "" }));
    d.call("sell.rules_apply", json!({}));
    assert_eq!((&d.lines()[0]["state"], &d.buys()[0]["state"]), (&json!("bought"), &json!("bought")));
}

#[test]
fn goods_already_sent_are_not_bought_again() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 0, Value::Null)], json!({}));
    d.shopify("shop");
    let mut o = order("1001", &json!(""), 1);
    o["node"]["lineItems"]["nodes"][0]["title"] = json!("모르는 상품");
    d.collect(vec![o.clone()]);
    assert_eq!(d.lines()[0]["state"], "link");
    o["node"]["fulfillments"] = json!([parcel(1, &json!({ "company": CJ, "number": "680000000012" }))]);
    o["node"]["lineItems"]["nodes"][0]["unfulfilledQuantity"] = json!(0);
    d.collect(vec![o]);
    d.call("sell.link", json!({ "id": d.lines()[0]["id"], "product_id": p["id"], "sku_id": p["skus"][0]["id"] }));
    assert_eq!((&d.lines()[0]["state"], d.buys().len()), (&json!("moving"), 0));
}

#[test]
fn a_starred_id_is_nobody() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "ours"), &[("", 9, Value::Null)], json!({}));
    let code = p["skus"][0]["code"].as_str().unwrap();
    let path = d.file(&format!("상품주문번호,주문번호,구매자명,구매자ID,수취인명,주문상태,상품명,옵션관리코드,수량,구매자연락처,통합배송지,우편번호\n\
        11,1,한지우,yh**,한지우,결제완료,우산,{code},1,010-0000-1234,서울 마포구 1,04001\n22,2,서도윤,yh**,서도윤,결제완료,우산,{code},1,010-0000-5678,서울 성동구 5,04766\n"));
    d.call("sell.orders_file", json!({ "channel_id": d.by_file("naver", "KRW"), "path": path }));
    assert_eq!(d.call("buyers.list", json!({})).as_array().unwrap().len(), 2);
}

#[test]
fn nothing_of_a_person_is_left_after_their_time() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 0, Value::Null)], json!({}));
    let code = p["skus"][0]["code"].as_str().unwrap();
    let path = d.file(&format!("注文番号,注文者名,お届け先名,お届け先電話番号,お届け先住所,商品名,商品管理番号,数量\nR-1,山田太郎,山田太郎,03-0000-1234,東京都渋谷区神南1-2-3,傘,{code},1\n"));
    d.call("sell.orders_file", json!({ "channel_id": d.by_file("sheet", "KRW"), "path": path }));
    assert_eq!(d.lines()[0]["area"], "東京都 渋谷区");
    d.sql(&format!("INSERT INTO jobs (id, is_on) VALUES ('inquiries.draft', 0); INSERT INTO inlets (id, kind, name, created_at) VALUES ('box', 'file', 'x', '{}')", now()));
    d.call("inquiries.paste", json!({ "inlet_id": "box", "text": "R-1 山田太郎 03-0000-1234 いつ届きますか" }));
    d.sql("UPDATE buyers SET last_at = '2010-01-01T00:00:00Z'; UPDATE inquiries SET at = '2010-01-01T00:00:00Z', state = 'done', draft = '山田太郎様'");
    jobs::run(&d.app, "buyers.erase").unwrap();
    let left: String = d.app.db().unwrap().query_row("SELECT area || (SELECT group_concat(text, '') FROM inquiry_messages) || (SELECT group_concat(draft || subject, '') FROM inquiries) FROM orders", [], |r| r.get(0)).unwrap();
    assert_eq!(left, "");
}

#[test]
fn a_change_waits_for_another_instead_of_failing() {
    let d = Day::start();
    let mut c = d.app.db().unwrap();
    let tx = c.transaction().unwrap();
    let _: i64 = tx.query_row("SELECT count(*) FROM jobs", [], |r| r.get(0)).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| d.sql("INSERT INTO jobs (id) VALUES ('another')"));
        std::thread::sleep(Duration::from_millis(50));
        tx.execute("INSERT INTO jobs (id) VALUES ('this')", []).unwrap();
        tx.commit().unwrap();
    });
}

#[test]
fn a_supplier_in_trouble_holds_up_nobody_else() {
    let d = Day::start();
    d.desk(json!("test-key"));
    let (api, page) = (d.supplier("api", "direct"), d.supplier("page", "direct"));
    // Newer products are read first.
    let last = d.product("양말", &page, &[("", 0, Value::Null)], json!({ "url": "https://shop.example/p/1" }));
    let next = d.product("장갑", &api, &[("빨강", 0, json!(5)), ("파랑", 0, json!(7))], json!({ "no": "112", "price": 3000 }));
    let first = d.product("우산", &api, &[("", 0, Value::Null)], json!({ "no": "111", "price": 3000 }));
    let read = || { jobs::run(&d.app, "pool.reread").unwrap(); };
    let read_at = |p: &Value| d.held(&p["id"])["offers"][0]["read_at"].clone();
    read();
    assert!(read_at(&last).is_string(), "a limit at one supplier stops the others");

    { let mut w = lock(&d.world); w.item = Some(item(&[("빨강", 5)])); w.drops = Some(d.app.data().join("shop.sqlite")); }
    d.sql("UPDATE offers SET read_at = NULL");
    read();
    assert_eq!(d.held(&first["id"])["offers"], json!([]));
    assert!(read_at(&next).is_string(), "an offer taken off during the reading stops the rest");
    // Blue is no longer on the page.
    assert_eq!(all(d.held(&next["id"])["skus"].as_array().unwrap(), "state"), ["ok", "out"]);
}

#[test]
fn a_second_reading_keeps_the_details() {
    let d = Day::start();
    d.desk(json!("test-key"));
    d.sql(&format!("INSERT INTO sources (id, kind, name, supplier_id, config, every, created_at) VALUES ('s', 'domeggook', 's', '{}', '{{\"words\":\"우산\"}}', 'hour', '{}')", d.supplier("api", "direct"), now()));
    lock(&d.world).found = vec![json!({ "no": 111, "title": "우산", "thumb": "https://cdn1.domeggook.com/t.jpg", "nick": "판매자", "price": 3000, "unitQty": 10, "qty": { "inventory": 500 }, "deli": { "who": "P", "fee": 3000 } })];
    let read = || { d.call("collect.source_run", json!({ "ids": ["s"] })); d.call("collect.finds", json!({})).as_array().unwrap().clone() };
    assert!(read().is_empty(), "one whose own page was not read is known only from the list");
    lock(&d.world).item = Some(item(&[("빨강", 5), ("파랑", 7)]));
    let first = read();
    lock(&d.world).found[0]["price"] = json!(3500);
    let second = read();
    let kept = |f: &Value| ["options", "local", "moq", "image", "img"].map(|k| f[k].clone());
    assert_eq!((&first[0]["options"], kept(&first[0])), (&json!(2), kept(&second[0])));
    assert_eq!(second[0]["price"], 3500.0);

    // Still being read when the next minute comes.
    d.sql("DELETE FROM jobs WHERE id = 'collect.new'; UPDATE sources SET last_at = NULL");
    let hold = d.app.hold("source.s");
    jobs::tick(&d.app);
    std::thread::sleep(Duration::from_millis(300));
    drop(hold);
    assert_eq!(crate::db::count(&d.app.db().unwrap(), "SELECT count(*) FROM jobs WHERE id = 'collect.new' AND error <> ''", []).unwrap(), 0);
}

#[test]
fn a_product_is_saved_and_removed_with_care() {
    let d = Day::start();
    let p = d.product("우산", &d.supplier("hand", "direct"), &[("", 5, Value::Null)], json!({}));
    let shop = d.shopify("shop");
    d.sql("UPDATE skus SET stock = 2");
    d.edit(&p, json!({ "name": "고친 이름" }));
    assert_eq!((&d.held(&p["id"])["name"], d.stock(&p)), (&json!("고친 이름"), json!(2)));

    d.collect(vec![order("1001", &p["skus"][0]["code"], 1)]);
    assert_eq!(d.fails("pool.remove", json!({ "ids": [p["id"]] })), "error.product_used");
    d.sql("UPDATE order_lines SET state = 'done'");
    d.list(&p, &shop);
    assert_eq!(d.fails("pool.remove", json!({ "ids": [p["id"]] })), "error.still_on_sale");
    d.sql("UPDATE channels SET gone = 1");
    assert_eq!(d.call("pool.remove", json!({ "ids": [p["id"]] }))["n"], 1);
}

#[test]
fn a_store_joined_again_is_the_same_shop() {
    let d = Day::start();
    d.desk(json!("test-key"));
    let p = d.product("우산", &d.supplier("hand", "ours"), &[("", 5, Value::Null)], json!({}));
    let join = || d.call("base.channel_save", json!({ "kind": "shopify", "values": { "store": "our-store.myshopify.com", "client_id": "x", "client_secret": "test-secret" } }))["id"].clone();
    let shop = join();
    d.collect(vec![order("1001", &p["skus"][0]["code"], 1)]);
    d.sql("UPDATE order_lines SET state = 'done'");
    d.call("base.channel_remove", json!({ "id": shop }));
    assert_eq!(join(), shop);
    d.call("sell.collect", json!({}));
    assert_eq!((all(&d.lines(), "state"), &d.call("buyers.list", json!({}))[0]["count"]), (vec![json!("done")], &json!(1)));
}

#[test]
fn every_product_picked_is_written() {
    let d = Day::start();
    d.desk(json!({ "name": "새 이름", "descr": "새 설명" }));
    let v = d.supplier("hand", "direct");
    let ids: Vec<Value> = (0..23).map(|n| { d.call("pool.save", json!({ "name": format!("상품 {n}"), "img": "ask", "offer": { "supplier_id": v, "price": 100 }, "skus": [{ "name": "" }] }))["id"].clone() }).collect();
    d.sql("UPDATE products SET name_by = '', descr_by = ''");
    assert_eq!(d.call("pool.write_text", json!({ "ids": ids }))["n"], 23);
}
