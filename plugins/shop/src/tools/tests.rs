use super::*;
use crate::app::METHODS;
use crate::inquiries::{Inlet, take};
use crate::link::{Ask, Person, Said};
use crate::net::{Mock, ok};
use crate::rpc::{lock, s};
use crate::tests::{Day, order};
use std::collections::BTreeSet;

/// What the screens can do, and the tool and action that does it.
const COVERED: &[(&str, &str)] = &[
    ("base.meta", "shop_setup"),
    ("base.home", "shop_today"),
    ("collect.finds", "shop_finds"),
    ("collect.find_keep", "edit_shop_find keep"),
    ("collect.find_state", "edit_shop_find drop"),
    ("collect.source_run", "edit_shop_find collect"),
    ("collect.read_url", "edit_shop_find add"),
    ("pool.products", "shop_products"),
    ("pool.save", "edit_shop_product update"),
    ("pool.stock_set", "edit_shop_product options"),
    ("pool.offers_save", "edit_shop_product order_suppliers"),
    ("pool.reread", "edit_shop_product reread"),
    ("pool.remove", "edit_shop_product remove"),
    ("pool.supplier_save", "edit_shop_supplier add"),
    ("pool.supplier_remove", "edit_shop_supplier remove"),
    ("sell.listings", "shop_listings"),
    ("sell.list_add", "edit_shop_listing send"),
    ("sell.list_send", "edit_shop_listing send"),
    ("sell.price_set", "edit_shop_listing price"),
    ("sell.price_calc", "edit_shop_listing price"),
    ("sell.price_send", "edit_shop_listing price"),
    ("sell.halt", "edit_shop_listing halt"),
    ("sell.resume", "edit_shop_listing resume"),
    ("sell.uploaded", "edit_shop_listing uploaded"),
    ("sell.recheck", "edit_shop_listing recheck"),
    ("sell.goods_file", "edit_shop_listing file"),
    ("sell.orders", "shop_orders"),
    ("sell.collect", "edit_shop_order collect"),
    ("sell.link", "edit_shop_order link"),
    ("sell.way_set", "edit_shop_order way"),
    ("sell.product_way", "edit_shop_product way"),
    ("sell.cancel", "edit_shop_order cancel"),
    ("sell.done", "edit_shop_order done"),
    ("sell.track", "edit_shop_order track"),
    ("sell.track_set", "edit_shop_order track"),
    ("sell.send", "edit_shop_order send_track"),
    ("sell.sent_file", "edit_shop_order sent_file"),
    ("sell.courier_file", "edit_shop_order courier_file"),
    ("sell.buys", "shop_buys"),
    ("sell.buy_add", "edit_shop_buy add"),
    ("sell.buy_sheet", "edit_shop_buy buy"),
    ("sell.buy_done", "edit_shop_buy buy"),
    ("sell.stock_in", "edit_shop_buy arrive"),
    ("sell.buy_drop", "edit_shop_buy drop"),
    ("buyers.list", "shop_buyers"),
    ("buyers.one", "shop_buyers"),
    ("buyers.same", "shop_buyers"),
    ("buyers.note", "edit_shop_buyer note"),
    ("buyers.merge", "edit_shop_buyer merge"),
    ("buyers.not_same", "edit_shop_buyer not_same"),
    ("inquiries.list", "shop_inquiries"),
    ("inquiries.pull", "edit_shop_inquiry pull"),
    ("inquiries.draft_set", "edit_shop_inquiry draft"),
    ("inquiries.send", "edit_shop_inquiry send"),
    ("inquiries.finish", "edit_shop_inquiry finish"),
    ("inquiries.reopen", "edit_shop_inquiry reopen"),
    ("inquiries.kind_set", "edit_shop_inquiry kind"),
    ("inquiries.task", "edit_shop_inquiry task"),
];

const SETTINGS: &str = "set once, by a person: what the shop stands on";
const KEYS: &str = "takes a key or a password";
const FILES: &str = "takes a file or a text the person has";
const WRITES: &str = "asks a model to write; the assistant writes itself";

/// What stays with the person, and why.
const LEFT_OUT: &[(&str, &str)] = &[
    ("base.base_set", SETTINGS),
    ("base.fx_read", SETTINGS),
    ("base.fx_use", SETTINGS),
    ("base.price_set", SETTINGS),
    ("base.keep_set", SETTINGS),
    ("base.job_on", SETTINGS),
    ("base.job_run", "each job has its own action"),
    ("base.channel_save", KEYS),
    ("base.channel_check", KEYS),
    ("base.channel_remove", SETTINGS),
    ("base.channel_on", SETTINGS),
    ("base.fav_set", "the side menu of the screen"),
    ("base.export", "a list on the screen as a file"),
    ("collect.find_image", "whether pictures may be used is a person's word"),
    ("pool.image_ok", "whether pictures may be used is a person's word"),
    ("collect.source_save", SETTINGS),
    ("collect.source_remove", SETTINGS),
    ("collect.source_on", SETTINGS),
    ("collect.source_file", FILES),
    ("collect.bulk_template", FILES),
    ("collect.bulk_read", FILES),
    ("collect.bulk_add", FILES),
    ("pool.write_text", WRITES),
    ("sell.orders_file", FILES),
    ("sell.invoice_file", FILES),
    ("sell.way_save", SETTINGS),
    ("sell.way_remove", SETTINGS),
    ("sell.rule_save", SETTINGS),
    ("sell.rule_move", SETTINGS),
    ("sell.rule_remove", SETTINGS),
    ("sell.rule_on", SETTINGS),
    ("sell.rules_apply", SETTINGS),
    ("buyers.contact", "contacts stay masked"),
    ("inquiries.paste", FILES),
    ("inquiries.file", FILES),
    ("inquiries.draft_write", WRITES),
    ("inquiries.same", "that the writer is the buyer is a person's word"),
    ("inquiries.inlet_save", KEYS),
    ("inquiries.inlet_check", KEYS),
    ("inquiries.inlet_remove", SETTINGS),
    ("inquiries.inlet_on", SETTINGS),
];

#[test]
fn every_button_has_a_tool_or_a_reason() {
    let all: BTreeSet<String> = METHODS.iter().flat_map(|(part, list)| list.iter().map(move |m| format!("{part}.{m}"))).collect();
    let named: Vec<&str> = COVERED.iter().chain(LEFT_OUT).map(|x| x.0).collect();
    let once: BTreeSet<String> = named.iter().map(|x| x.to_string()).collect();
    assert_eq!(once.len(), named.len(), "named twice");
    assert_eq!(all.difference(&once).collect::<Vec<_>>(), Vec::<&String>::new(), "neither covered nor left out");
    assert_eq!(once.difference(&all).collect::<Vec<_>>(), Vec::<&String>::new(), "no such method");
    let tools = list(false);
    for (method, by) in COVERED {
        let (tool, act) = by.split_once(' ').unwrap_or((by, ""));
        let t = tools.iter().find(|t| t["name"] == tool).unwrap_or_else(|| panic!("{method}: no tool {tool}"));
        let acts = &t["inputSchema"]["properties"]["action"]["enum"];
        assert!(act.is_empty() || acts.as_array().unwrap().contains(&json!(act)), "{method}: {tool} has no {act}");
    }
}

#[test]
fn tools_are_as_the_app_takes_them() {
    let fits = |n: &str| n.len() <= 64 && !n.contains("__") && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    for t in list(false) {
        let name = t["name"].as_str().unwrap();
        assert!(fits(name), "{name}");
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        for (k, p) in props {
            assert!(p.is_object(), "{name}: `{k}` is not described");
        }
        for a in t["ask"].as_array().into_iter().flatten() {
            assert!(props["action"]["enum"].as_array().unwrap().contains(a), "{name}: {a}");
        }
        assert!(t["description"].as_str().unwrap().len() < 3000, "{name}");
    }
}

fn can(d: &Day, name: &str, args: Value) -> Value {
    call(&d.app, name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))
}

fn cannot(d: &Day, name: &str, args: Value) -> String {
    call(&d.app, name, &args, None, false).unwrap_err().1
}

fn shown(d: &Day, name: &str, args: &Value) -> Value {
    card(&d.app, name, args, "ko").unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))
}

/// The card, and then the call the person allowed.
fn allow(d: &Day, name: &str, args: Value) -> (Value, Value) {
    let c = shown(d, name, &args);
    let r = call(&d.app, name, &args, Some(&c["stamp"]), false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1));
    (c, r)
}

fn row<'a>(card: &'a Value, label: &str) -> &'a str {
    card["rows"].as_array().unwrap().iter().find(|r| r["label"] == label).unwrap_or_else(|| panic!("no {label} in {card}"))["value"].as_str().unwrap()
}

fn first(d: &Day, name: &str, args: Value) -> Value {
    can(d, name, args)["result"][0].clone()
}

#[test]
fn a_day_done_by_an_assistant() {
    let d = Day::start();
    d.shopify();
    can(&d, "edit_shop_supplier", json!({ "action": "add", "name": "이우잡화", "currency": "cny" }));
    can(&d, "edit_shop_find", json!({ "action": "add", "name": "접이식 우산", "supplier": "이우잡화", "price": 26, "options": ["네이비", "그레이"] }));
    let found = first(&d, "shop_finds", json!({}));
    assert_eq!((&found["supplier"], &found["cost"]), (&json!("이우잡화"), &json!(5200.0)));
    let kept = can(&d, "edit_shop_find", json!({ "action": "keep", "ids": [found["id"]] }));
    let no = s(&kept["result"]["products"][0], "no");
    assert!(no.starts_with('P'), "{kept}");

    // The pictures are a person's word.
    let list = json!({ "action": "send", "items": [{ "product": no, "shop": "우리 상점" }] });
    assert!(card(&d.app, "edit_shop_listing", &list, "ko").unwrap_err().1.contains("pictures"));
    let id = d.call("pool.products", json!({}))[0]["id"].clone();
    d.call("pool.image_ok", json!({ "ids": [id] }));
    let (c, sent) = allow(&d, "edit_shop_listing", list);
    let calc = first(&d, "shop_listings", json!({ "shop": "우리 상점" }))["calc"].as_f64().unwrap();
    let price = money("ko", calc, "KRW");
    assert_eq!(c["title"], "쇼핑몰에 상품을 올릴까요?");
    assert!(row(&c, "우리 상점").starts_with(&format!("접이식 우산 ({no}) · {price} · 개당 순이익 ")), "{c}");
    assert_eq!(sent["result"]["new"]["sent"], 1);

    let l = first(&d, "shop_listings", json!({}));
    let (c, _) = allow(&d, "edit_shop_listing", json!({ "action": "price", "prices": [{ "id": l["id"], "price": 14200 }] }));
    assert_eq!(row(&c, "우리 상점"), format!("접이식 우산 ({no}) · {price} → 14,200원 · 개당 순이익 {} → 8,574원", money("ko", crate::calc::margin(calc, 5200.0, 3.0), "KRW")));
    assert_eq!(first(&d, "shop_listings", json!({}))["sent_price"], 14200.0);

    let sku = s(&first(&d, "shop_products", json!({ "search": no }))["skus"][0], "code");
    lock(&d.store).orders = vec![order("1001", &sku, 2, "PAID")];
    assert_eq!(can(&d, "edit_shop_order", json!({ "action": "collect" }))["summary"], "1 new orders.");
    let line = first(&d, "shop_orders", json!({ "step": "buy" }));
    assert_eq!((&line["shop"], &line["sku"], &line["who"], &line["supplier"]), (&json!("우리 상점"), &json!(sku), &json!("한*우"), &json!("이우잡화")));

    let buy = first(&d, "shop_buys", json!({ "state": "buy" }));
    let (c, bought) = allow(&d, "edit_shop_buy", json!({ "action": "buy", "ids": [buy["no"]], "rate": 210 }));
    assert_eq!(row(&c, "이우잡화"), "접이식 우산 네이비 × 2 · 52.00 CNY (10,920원)");
    assert!(row(&c, "안내").contains("전화번호"));
    let file = d.app.data().join(bought["files"][0].as_str().unwrap());
    assert!(file.is_file());
    assert_eq!(d.lines()[0]["cost"], 10920.0);

    let send = json!({ "action": "send_track", "lines": [{ "id": "1001", "courier": "cj", "track": "600000000001" }] });
    let (c, r) = allow(&d, "edit_shop_order", send);
    assert_eq!(row(&c, "우리 상점"), "#1001 · 접이식 우산 네이비 × 2 · CJ대한통운 600000000001");
    assert!(row(&c, "안내").contains("발송 안내"));
    assert_eq!((&r["result"]["sent"], &d.lines()[0]["state"]), (&json!(1), &json!("moving")));
    assert!(cannot(&d, "edit_shop_order", json!({ "action": "cancel", "ids": ["1001"] })).contains("`moving`"));
    can(&d, "edit_shop_order", json!({ "action": "done", "ids": ["#1001"] }));
    assert_eq!(d.lines()[0]["state"], "done");
}

#[test]
fn nothing_goes_out_without_the_card_of_now() {
    let d = Day::start();
    let v = d.supplier("한빛상사", "KRW", "direct");
    d.product(&v, 5200.0, json!({}));
    d.shopify();
    let args = json!({ "action": "send", "items": [{ "product": "P000001", "shop": "shopify" }] });
    assert!(cannot(&d, "edit_shop_listing", args.clone()).contains("approval"));
    let c = shown(&d, "edit_shop_listing", &args);
    // The card reads the same in any language, but the cost changed since.
    assert_eq!(card(&d.app, "edit_shop_listing", &args, "fr").unwrap()["stamp"], c["stamp"]);
    can(&d, "edit_shop_product", json!({ "action": "update", "product": "P000001", "price": 9000 }));
    let stale = call(&d.app, "edit_shop_listing", &args, Some(&c["stamp"]), false).unwrap_err().1;
    assert!(stale.contains("changed after"), "{stale}");
    assert!(!lock(&d.store).asked.contains(&"Make".to_string()));
}

#[test]
fn a_long_list_is_shortened_but_all_of_it_is_stamped() {
    let d = Day::start();
    let v = d.supplier("한빛상사", "KRW", "ours");
    let nos: Vec<String> = (0..25).map(|n| s(&d.product(&v, 5200.0, json!({ "name": format!("우산 {n}") })), "no")).collect();
    let args = json!({ "action": "remove", "products": nos });
    let c = shown(&d, "edit_shop_product", &args);
    let lines: Vec<&str> = row(&c, "상품").lines().collect();
    assert_eq!((lines.len(), lines[20]), (21, "외 5개"));
    let mut fewer = args.clone();
    fewer["products"].as_array_mut().unwrap().pop();
    assert_ne!(shown(&d, "edit_shop_product", &fewer)["stamp"], c["stamp"]);
    let say = Say::new(&d.app, "ko").unwrap();
    let long = "가".repeat(3000);
    assert_eq!(fit(&say, "답", &[long]).iter().map(|r| s(r, "value").chars().count()).collect::<Vec<_>>(), [1400, 1400, 200]);
}

#[test]
fn a_shop_that_takes_a_file_gets_one() {
    let d = Day::start();
    let v = d.supplier("한빛상사", "KRW", "ours");
    d.product(&v, 5200.0, json!({ "skus": [{ "name": "네이비", "stock": 3 }] }));
    d.call("base.channel_save", json!({ "kind": "naver", "name": "스마트스토어", "currency": "KRW", "values": {} }));
    let (c, r) = allow(&d, "edit_shop_listing", json!({ "action": "send", "items": [{ "product": "P000001", "shop": "스마트스토어", "price": 14200 }] }));
    assert!(row(&c, "스마트스토어 (파일)").contains("14,200원"));
    assert!(row(&c, "안내").contains("판매자센터"));
    assert!(d.app.data().join(r["files"][0].as_str().unwrap()).is_file());
    let id = first(&d, "shop_listings", json!({}))["id"].clone();
    can(&d, "edit_shop_listing", json!({ "action": "uploaded", "ids": [id], "no": "77" }));
    let l = first(&d, "shop_listings", json!({ "state": "on" }));
    assert_eq!((&l["no"], &l["in_file"]), (&json!("77"), &json!(false)));
    assert!(cannot(&d, "edit_shop_listing", json!({ "action": "recheck", "ids": [id] })).contains("API"));

    let path = d.app.data().join("orders.csv");
    std::fs::write(&path, "상품주문번호,주문번호,구매자명,수취인명,수취인연락처1,배송지,주문상태,상품명,옵션정보,수량\n9,5,한지우,한지우,010-0000-1204,서울 마포구 월드컵로 12,결제완료,접이식 우산,네이비,1\n").unwrap();
    d.call("sell.orders_file", json!({ "channel_id": d.call("base.meta", json!({}))["channels"][0]["id"], "path": path }));
    let (c, r) = allow(&d, "edit_shop_order", json!({ "action": "courier_file" }));
    assert!(row(&c, "안내").contains("전화번호"));
    assert!(!c.to_string().contains("010-0000"));
    assert!(d.app.data().join(r["files"][0].as_str().unwrap()).is_file());
    let (_, r) = allow(&d, "edit_shop_order", json!({ "action": "send_track", "lines": [{ "id": "5", "track": "600000000002" }] }));
    assert_eq!((r["files"].as_array().unwrap().len(), &d.lines()[0]["state"]), (1, &json!("moving")));
    assert_eq!((&r["result"]["to_upload"], r["result"].get("sent")), (&json!(1), None));
    assert!(r["summary"].as_str().unwrap().contains("uploads the saved file"), "{r}");
}

#[test]
fn a_product_is_changed_by_its_names() {
    let d = Day::start();
    d.supplier("이우잡화", "CNY", "direct");
    let v = d.supplier("한빛상사", "KRW", "ours");
    d.product(&v, 5200.0, json!({}));
    let p = |d: &Day| first(d, "shop_products", json!({}));
    let sku = s(&p(&d)["skus"][0], "code");
    can(&d, "edit_shop_product", json!({ "action": "options", "product": "p000001", "options": [{ "sku": sku, "stock": 4 }, { "name": "카키", "extra": 300 }] }));
    let now = p(&d);
    assert_eq!((&now["skus"][0]["stock"], &now["skus"][2]["name"], &now["skus"][2]["cost"]), (&json!(4), &json!("카키"), &json!(5500.0)));
    assert!(cannot(&d, "edit_shop_product", json!({ "action": "options", "product": "P000001", "options": [{ "name": "네이비" }] })).contains("same name"));

    can(&d, "edit_shop_product", json!({ "action": "add_supplier", "product": "P000001", "supplier": "이우잡화", "price": 20 }));
    assert!(cannot(&d, "edit_shop_product", json!({ "action": "order_suppliers", "product": "P000001", "suppliers": ["이우잡화"] })).contains("한빛상사"));
    can(&d, "edit_shop_product", json!({ "action": "order_suppliers", "product": "P000001", "suppliers": ["이우잡화", "한빛상사"] }));
    let offers = p(&d)["offers"].clone();
    assert_eq!((&offers[0]["supplier"], &offers[0]["now"], &offers[1]["now"]), (&json!("이우잡화"), &json!(true), &json!(false)));
    let (c, _) = allow(&d, "edit_shop_product", json!({ "action": "drop_supplier", "product": "P000001", "supplier": "이우잡화" }));
    assert_eq!(row(&c, "공급처"), "이우잡화");
    assert!(card(&d.app, "edit_shop_product", &json!({ "action": "drop_supplier", "product": "P000001", "supplier": "한빛상사" }), "ko").is_err());

    can(&d, "edit_shop_product", json!({ "action": "way", "product": "P000001", "way": "직접 전달" }));
    assert_eq!(p(&d)["way"], "직접 전달");
    allow(&d, "edit_shop_product", json!({ "action": "drop_options", "product": "P000001", "skus": [sku] }));
    assert_eq!(p(&d)["skus"].as_array().unwrap().len(), 2);
    let wrong = cannot(&d, "edit_shop_product", json!({ "action": "way", "product": "P000001", "way": "비둘기" }));
    assert!(wrong.contains("우리 창고 택배"), "{wrong}");
    assert!(cannot(&d, "edit_shop_product", json!({ "action": "way", "product": "P000001", "price": 3 })).contains("does not take `price`"));
    assert!(cannot(&d, "edit_shop_product", json!({ "action": "way" })).contains("needs `product`"));
}

#[test]
fn readers_see_no_contact_and_no_inner_id() {
    let d = Day::start();
    let v = d.supplier("한빛상사", "KRW", "direct");
    let p = d.product(&v, 5200.0, json!({}));
    let shop = d.shopify();
    d.call("sell.list_add", json!({ "items": [{ "product_id": p["id"], "channel_id": shop, "price": 14200 }] }));
    lock(&d.store).orders = vec![order("1001", &s(&p["skus"][0], "code"), 2, "PAID")];
    d.call("sell.collect", json!({}));
    let buyer = first(&d, "shop_buyers", json!({}));
    can(&d, "edit_shop_buyer", json!({ "action": "note", "buyer": buyer["no"], "text": "한지우 님, 문 앞에 두기" }));
    can(&d, "edit_shop_buyer", json!({ "action": "note", "buyer": buyer["no"], "text": "선물 포장" }));
    let note = s(&first(&d, "shop_buyers", json!({})), "note");
    assert!(note.ends_with("선물 포장") && note.contains("문 앞") && !note.contains("한지우"), "{note}");

    for t in read::tools() {
        let name = t["name"].as_str().unwrap();
        let text = can(&d, name, json!({})).to_string();
        for hidden in ["한지우", "1204\"", "010-0000", "월드컵로", "jiwoo", "client_id", "product_id", "channel_id", "supplier_id", "buyer_id", "sku_id", "way_id"] {
            if name == "shop_buyers" && hidden == "1204\"" {
                continue;
            }
            assert!(!text.contains(hidden), "{name}: {hidden} in {text}");
        }
    }
}

fn desk(kind: &str) -> (Day, String) {
    let app = App::test(Box::new(Mock::new(|_| ok(json!({ "message": { "id": "m-9" } })))));
    *lock(&app.host.stand_in) = Some(Arc::new(|_: &str, _: &Value| Ok(json!({ "value": "k" }))));
    let c = app.db().unwrap();
    c.execute("INSERT INTO inlets (id, kind, name, who, url, config, is_on, created_at) VALUES ('in', ?1, '상담', '', '', '{}', 1, '2026-12-26T00:00:00Z')", [kind]).unwrap();
    let inlet = Inlet { id: "in".into(), kind: kind.into(), name: "상담".into(), who: String::new(), config: json!({}) };
    let said = Said { ext_id: "1".into(), at: "2026-12-26T01:00:00Z".into(), me: false, text: "언제 와요? 010-0000-1204".into(), file: false };
    take(&c, &inlet, &[Ask { ext_id: "a".into(), who: Person { name: "한지우".into(), ..Default::default() }, messages: vec![said], ..Default::default() }]).unwrap();
    let d = Day { app, store: Arc::default() };
    let id = s(&first(&d, "shop_inquiries", json!({})), "id");
    (d, id)
}

#[test]
fn an_answer_is_read_before_it_is_sent() {
    let (d, id) = desk("channel");
    let q = first(&d, "shop_inquiries", json!({}));
    assert_eq!((&q["from"], &q["who"], q.get("tried")), (&json!("상담"), &json!("한*우"), None));
    assert!(!q.to_string().contains("1204"));
    let send = |text: &str| json!({ "action": "send", "id": id, "text": text });
    assert!(card(&d.app, "edit_shop_inquiry", &send("[name] 님, 내일 가요"), "ko").unwrap_err().1.contains("hidden"));
    assert!(card(&d.app, "edit_shop_inquiry", &json!({ "action": "send", "id": id }), "ko").unwrap_err().1.contains("no draft"));
    can(&d, "edit_shop_inquiry", json!({ "action": "draft", "id": id, "text": "내일 도착해요" }));
    let (c, r) = allow(&d, "edit_shop_inquiry", json!({ "action": "send", "id": id }));
    assert_eq!((row(&c, "받는 사람"), row(&c, "보낼 답")), ("한*우 · 상담", "내일 도착해요"));
    assert!(row(&c, "문의").contains("언제 와요?"));
    assert_eq!(r["summary"], "Sent.");
    assert_eq!(first(&d, "shop_inquiries", json!({ "state": "sent" }))["id"], json!(id));
    assert!(card(&d.app, "edit_shop_inquiry", &send("또 보내요"), "ko").unwrap_err().1.contains("answered"));

    let (d, id) = desk("file");
    let args = json!({ "action": "send", "id": id, "text": "내일 도착해요" });
    assert!(card(&d.app, "edit_shop_inquiry", &args, "ko").unwrap_err().1.contains("finish"));
    can(&d, "edit_shop_inquiry", json!({ "action": "finish", "id": id, "text": "내일 도착해요" }));
    assert_eq!(first(&d, "shop_inquiries", json!({ "state": "sent" }))["id"], json!(id));
}

#[test]
fn writes_amounts_as_each_language_does() {
    for (lang, v, cur, want) in [
        ("ko", 1234567.0, "KRW", "1,234,567원"),
        ("en", -14200.0, "KRW", "-14,200 KRW"),
        ("en", 0.5, "USD", "0.50 USD"),
        ("es", 1234.5, "EUR", "1234,50 EUR"),
        ("es", 12345.5, "EUR", "12.345,50 EUR"),
        ("fr", 12345.0, "JPY", "12\u{202f}345 JPY"),
        ("pt-BR", 1234.5, "BRL", "1.234,50 BRL"),
        ("ko", 52.0, "CNY", "52.00 CNY"),
    ] {
        assert_eq!(money(lang, v, cur), want);
    }
}

#[test]
fn every_card_is_written_in_every_language() {
    let app = App::test(Box::new(Mock::new(|_| Default::default())));
    let texts = app.env().texts;
    let used: BTreeSet<&str> = [include_str!("goods.rs"), include_str!("orders.rs"), include_str!("people.rs"), include_str!("mod.rs")]
        .iter()
        .flat_map(|src| src.split('"').filter(|x| x.starts_with("card.") && !x.contains(['{', ' '])))
        .chain(["card.halt", "card.resume"])
        .collect();
    assert!(used.len() > 25);
    for lang in crate::LANGS {
        for key in &used {
            assert_ne!(&texts.t(lang, key, &[]), key, "{lang}");
        }
    }
}
