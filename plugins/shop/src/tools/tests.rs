use super::cover::{COVERED, LEFT_OUT};
use super::*;
use crate::app::METHODS;
use crate::inquiries::{Inlet, take};
use crate::link::{Ask, Person, Said};
use crate::net::{Mock, ok};
use crate::rpc::{lock, s};
use crate::tests::{Day, order};
use std::collections::BTreeSet;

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
fn what_asks_on_the_screen_asks_in_a_tool() {
    for m in ASKS {
        assert!(COVERED.iter().chain(LEFT_OUT).any(|x| x.0 == m), "no such method: {m}");
    }
    let tools = list(false);
    let asking = |by: &str| by.split_once(' ').is_some_and(|(tool, act)| tools.iter().any(|t| t["name"] == tool && t["ask"].as_array().is_some_and(|a| a.contains(&json!(act)))));
    // These save more than what asks: only taking an option or a supplier off, or a key, does.
    let parts = ["pool.save", "pool.offers_save", "base.channel_save"];
    for (m, by) in COVERED.iter().filter(|x| ASKS.contains(&x.0)) {
        assert!(parts.contains(m) || asking(by), "{m}: {by} does not ask");
    }
    for (m, by) in COVERED.iter().filter(|x| !ASKS.contains(&x.0) && asking(x.1)) {
        assert!(["sell.price_set", "sell.price_calc"].contains(m), "{m}: {by} asks and the screen does not");
    }
}

#[test]
fn every_table_says_who_reads_and_changes_it() {
    let app = App::test(Box::new(Mock::new(|_| Default::default())));
    let (data, tools) = (data(), list(false));
    let tables = crate::db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(data.as_object().unwrap().keys().collect::<BTreeSet<_>>(), tables.iter().collect::<BTreeSet<_>>());
    for (table, of) in data.as_object().unwrap() {
        for (side, reads) in [("reads", true), ("changes", false)] {
            let names = of[side].as_array().unwrap();
            assert!(!names.is_empty() || of["why"].is_string(), "{table}");
            for n in names {
                assert!(tools.iter().any(|t| t["name"] == *n && t["annotations"]["readOnlyHint"] == reads), "{table}: {n}");
            }
        }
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

fn set(d: &Day) -> Value {
    can(d, "shop_setup", json!({}))["result"].clone()
}

#[test]
fn what_is_set_once_is_read_and_changed() {
    let d = Day::start();
    let (c, _) = allow(&d, "edit_shop_settings", json!({ "action": "currency", "currency": "USD" }));
    assert_eq!(row(&c, "기준 통화"), "KRW → USD");
    assert_eq!((&set(&d)["currency"], &set(&d)["currency_can_change"]), (&json!("USD"), &json!(true)));
    allow(&d, "edit_shop_settings", json!({ "action": "currency", "currency": "KRW" }));
    let v = d.supplier("이우잡화", "CNY", "direct");
    d.product(&v, 20.0, json!({}));
    assert!(card(&d.app, "edit_shop_settings", &json!({ "action": "currency", "currency": "USD" }), "ko").unwrap_err().1.contains("cannot change"));
    can(&d, "edit_shop_settings", json!({ "action": "price_rule", "times": 3, "floor": null }));
    assert_eq!(set(&d)["price"], json!({ "times": 3.0, "floor": 3000.0, "unit": 100.0 }));
    allow(&d, "edit_shop_settings", json!({ "action": "keep_years", "years": 2 }));
    can(&d, "edit_shop_settings", json!({ "action": "show_currencies", "hide": ["EUR"], "show": ["BRL"] }));
    can(&d, "edit_shop_settings", json!({ "action": "favorites", "screens": ["stock"] }));
    let now = set(&d);
    assert_eq!((&now["contacts_stay_years"], &now["favorites"]), (&json!(2), &json!(["stock"])));
    let shown = now["rates_shown"].as_array().unwrap();
    assert!(shown.contains(&json!("BRL")) && !shown.contains(&json!("EUR")));
    can(&d, "edit_shop_settings", json!({ "action": "favorites", "screens": [] }));
    assert_eq!(set(&d)["favorites"], json!([]));
    for (args, why) in [
        (json!({ "action": "show_currencies", "hide": ["CNY"] }), "always shows"),
        (json!({ "action": "price_rule" }), "Nothing to change"),
        (json!({ "action": "price_rule", "times": "3" }), "a number"),
        (json!({ "action": "price_rule", "unit": 0 }), "more than 0"),
        (json!({ "action": "keep_years", "years": 20 }), "10 or less"),
        (json!({ "action": "favorites", "screens": ["home"] }), "one of"),
        (json!({ "action": "keep_years", "years": 2 }), "approval"),
    ] {
        let said = cannot(&d, "edit_shop_settings", args.clone());
        assert!(said.contains(why), "{args}: {said}");
    }

    can(&d, "edit_shop_job", json!({ "action": "off", "jobs": ["sell.halt"] }));
    let on = |d: &Day| set(d)["runs_by_itself"].as_array().unwrap().iter().find(|j| j["id"] == "sell.halt").unwrap()["on"].clone();
    assert_eq!(on(&d), false);
    let (c, _) = allow(&d, "edit_shop_job", json!({ "action": "on", "jobs": ["sell.halt"] }));
    assert_eq!((row(&c, "하는 일"), on(&d)), ("품절이면 판매 멈추기", json!(true)));
    allow(&d, "edit_shop_job", json!({ "action": "run", "jobs": ["buyers.erase"] }));
    assert!(cannot(&d, "edit_shop_job", json!({ "action": "off", "jobs": ["sell.nothing"] })).contains("one of"));
}

#[test]
fn a_menu_screen_is_a_favorite_by_its_name() {
    let src = include_str!("../../ui/erp.js");
    let menu = &src[src.find("const MENU").unwrap()..src.find("const UI").unwrap()];
    let ids: Vec<&str> = menu.split("[['").flat_map(|x| x.split('\'')).filter(|x| setup::SCREENS.contains(x)).collect();
    for id in setup::SCREENS {
        assert!(ids.contains(&id), "{id}");
    }
}

#[test]
fn a_shop_is_changed_without_its_key() {
    let d = Day::start();
    let id = d.shopify();
    let asked = lock(&d.store).asked.len();
    can(&d, "edit_shop_channel", json!({ "action": "update", "shop": "우리 상점", "name": "새 이름", "fee": 4, "unpaid": true }));
    let shop = set(&d)["shops"][0].clone();
    assert_eq!((&shop["name"], &shop["fee"], &shop["unpaid"]), (&json!("새 이름"), &json!(4.0), &json!(true)));
    let c = d.app.db().unwrap();
    let store: String = c.query_row("SELECT config ->> 'store' || (config ->> 'client_id') FROM channels WHERE id = ?1", [&id], |r| r.get(0)).unwrap();
    assert!(!store.is_empty() && lock(&d.store).asked.len() == asked, "{store}");
    assert!(cannot(&d, "edit_shop_channel", json!({ "action": "update", "shop": "새 이름", "currency": "USD" })).contains("sheet"));
    assert!(cannot(&d, "edit_shop_channel", json!({ "action": "add", "kind": "shopify", "name": "또" })).contains("one of"));
    can(&d, "edit_shop_channel", json!({ "action": "add", "kind": "sheet", "name": "작은 가게", "currency": "USD" }));
    assert!(cannot(&d, "edit_shop_channel", json!({ "action": "add", "kind": "naver", "name": "작은 가게" })).contains("already"));
    can(&d, "edit_shop_channel", json!({ "action": "off", "shop": "작은 가게" }));
    assert_eq!(set(&d)["shops"][1]["on"], false);
    allow(&d, "edit_shop_channel", json!({ "action": "on", "shop": "작은 가게" }));
    let (c, _) = allow(&d, "edit_shop_channel", json!({ "action": "remove", "shop": "작은 가게" }));
    assert_eq!((row(&c, "쇼핑몰"), set(&d)["shops"].as_array().unwrap().len()), ("작은 가게", 1));
}

#[test]
fn shipping_is_set_by_its_names() {
    let d = Day::start();
    let way = |d: &Day, name: &str| set(d)["shipping_ways"].as_array().unwrap().iter().find(|w| w["name"] == name).cloned();
    can(&d, "edit_shop_way", json!({ "action": "update", "way": "직접 전달", "fee": 7000, "free_from": 90000 }));
    assert_eq!((&way(&d, "직접 전달").unwrap()["fee"], &way(&d, "직접 전달").unwrap()["free_from"]), (&json!(7000.0), &json!(90000.0)));
    can(&d, "edit_shop_way", json!({ "action": "update", "way": "직접 전달", "fee": 6000 }));
    assert_eq!(way(&d, "직접 전달").unwrap()["free_from"], 90000.0);
    can(&d, "edit_shop_way", json!({ "action": "update", "way": "직접 전달", "free_from": null, "name": "Hand delivery" }));
    assert_eq!(way(&d, "Hand delivery").unwrap()["free_from"], Value::Null);
    can(&d, "edit_shop_way", json!({ "action": "add", "name": "퀵", "sender": "ours", "courier": "가상퀵" }));
    can(&d, "edit_shop_rule", json!({ "action": "add", "term": "amount", "value": "100000", "way": "퀵" }));
    assert!(card(&d.app, "edit_shop_way", &json!({ "action": "remove", "way": "퀵" }), "ko").is_err());
    let rules = |d: &Day| set(d)["shipping_rules"].as_array().unwrap().clone();
    let (first, last) = (rules(&d)[0].clone(), rules(&d).last().unwrap().clone());
    assert_eq!((&first["term"], &first["way"], &first["position"]), (&json!("amount"), &json!("퀵"), &json!(1)));
    can(&d, "edit_shop_rule", json!({ "action": "move", "rule": first["id"], "position": 9 }));
    assert_eq!(rules(&d)[rules(&d).len() - 2]["id"], first["id"]);
    can(&d, "edit_shop_rule", json!({ "action": "move", "rule": first["id"], "position": 1 }));
    can(&d, "edit_shop_rule", json!({ "action": "off", "rule": first["id"] }));
    assert_eq!((&rules(&d)[0]["id"], &rules(&d)[0]["on"]), (&first["id"], &json!(false)));
    assert!(cannot(&d, "edit_shop_rule", json!({ "action": "update", "rule": first["id"], "term": "place" })).contains("needs its `value`"));
    assert!(cannot(&d, "edit_shop_rule", json!({ "action": "off", "rule": last["id"] })).contains("every order that is left"));
    can(&d, "edit_shop_rule", json!({ "action": "update", "rule": last["id"], "way": "퀵" }));
    assert_eq!(rules(&d).last().unwrap()["way"], "퀵");
    let (c, _) = allow(&d, "edit_shop_rule", json!({ "action": "remove", "rule": first["id"] }));
    assert_eq!(row(&c, "주문 금액"), "100,000원 이상");
    can(&d, "edit_shop_rule", json!({ "action": "apply" }));
    can(&d, "edit_shop_rule", json!({ "action": "update", "rule": last["id"], "way": "Hand delivery" }));
    allow(&d, "edit_shop_way", json!({ "action": "remove", "way": "퀵" }));
    assert!(way(&d, "퀵").is_none());
}

#[test]
fn a_way_that_came_along_keeps_following_the_language() {
    let d = Day::start();
    let text = |lang: &str| d.app.env().texts.t(lang, "way.ours", &[]);
    can(&d, "edit_shop_way", json!({ "action": "update", "way": "ours", "name": text("fr"), "fee": 1 }));
    assert!(set(&d)["shipping_ways"].as_array().unwrap().iter().any(|w| w["name"] == json!(text("ko")) && w["fee"] == 1.0));
}

#[test]
fn where_things_come_from_is_set_without_a_key() {
    let d = Day::start();
    *lock(&d.app.host.stand_in) = Some(Arc::new(|_: &str, _: &Value| Ok(Value::Null)));
    d.supplier("한빛상사", "KRW", "direct");
    can(&d, "edit_shop_source", json!({ "action": "add", "kind": "page", "name": "주소", "supplier": "한빛상사", "every": "hand", "urls": ["https://example.com/a"] }));
    can(&d, "edit_shop_source", json!({ "action": "update", "source": "주소", "name": "새 주소" }));
    can(&d, "edit_shop_source", json!({ "action": "off", "source": "새 주소" }));
    let got = set(&d)["sources"][0].clone();
    assert_eq!((&got["config"]["urls"][0], &got["every"], &got["supplier"], &got["on"]), (&json!("https://example.com/a"), &json!("hand"), &json!("한빛상사"), &json!(false)));
    for (args, why) in [
        (json!({ "action": "add", "kind": "domeggook", "name": "도매꾹", "words": "우산" }), "types the key"),
        (json!({ "action": "add", "kind": "page", "name": "x", "urls": ["ftp://a"] }), "web address"),
        (json!({ "action": "add", "kind": "file", "name": "x" }), "needs a `supplier`"),
        (json!({ "action": "update", "source": "새 주소", "words": "x" }), "does not take `words`"),
        (json!({ "action": "add", "kind": "file", "name": "x", "key": "k" }), "does not take `key`"),
    ] {
        let said = cannot(&d, "edit_shop_source", args.clone());
        assert!(said.contains(why), "{args}: {said}");
    }
    assert_eq!(set(&d)["suppliers"].as_array().unwrap().len(), 1);
    allow(&d, "edit_shop_source", json!({ "action": "remove", "source": "새 주소" }));
    assert_eq!(set(&d)["sources"], json!([]));

    let add = json!({ "action": "add", "name": "판매자센터", "url": "https://example.com/asks", "mall": "naver" });
    assert!(cannot(&d, "edit_shop_inlet", add.clone()).contains("on a card"));
    assert_eq!(row(&allow(&d, "edit_shop_inlet", add).0, "판매자센터 문의 주소"), "https://example.com/asks");
    let moved = json!({ "action": "address", "source": "판매자센터", "url": "https://example.com/b" });
    assert!(cannot(&d, "edit_shop_inlet", moved.clone()).contains("on a card"));
    assert!(cannot(&d, "edit_shop_inlet", json!({ "action": "update", "source": "판매자센터", "url": "https://example.com/b" })).contains("does not take `url`"));
    assert_eq!(row(&allow(&d, "edit_shop_inlet", moved).0, "판매자센터 문의 주소"), "https://example.com/b");
    let got = set(&d)["inquiry_sources"][0].clone();
    assert_eq!((&got["url"], &got["mall"]), (&json!("https://example.com/b"), &json!("naver")));
    can(&d, "edit_shop_inquiry", json!({ "action": "add", "source": "판매자센터", "message": "언제 와요?" }));
    assert_eq!(first(&d, "shop_inquiries", json!({}))["from"], "판매자센터");
    assert!(cannot(&d, "edit_shop_inlet", json!({ "action": "address", "source": "판매자센터", "url": "http://a" })).contains("web address"));
    allow(&d, "edit_shop_inlet", json!({ "action": "remove", "source": "판매자센터" }));
    assert_eq!(set(&d)["inquiry_sources"], json!([]));

    let (d, _) = desk("mail");
    can(&d, "edit_shop_inlet", json!({ "action": "update", "source": "상담", "name": "메일" }));
    assert!(cannot(&d, "edit_shop_inlet", json!({ "action": "address", "source": "메일", "url": "https://example.com" })).contains("kind `file`"));
    assert!(cannot(&d, "edit_shop_inquiry", json!({ "action": "add", "source": "메일", "message": "x" })).contains("`pull`"));
}

#[test]
fn what_does_not_fit_is_refused_by_every_tool() {
    let d = Day::start();
    for t in list(false) {
        let name = t["name"].as_str().unwrap();
        assert!(cannot(&d, name, json!({ "nothing_like_it": 1 })).contains("does not take `nothing_like_it`"), "{name}");
    }
    assert!(cannot(&d, "shop_orders", json!({ "step": "lost" })).contains("one of: link"));
    assert!(cannot(&d, "shop_orders", json!({ "from": "yesterday" })).contains("YYYY-MM-DD"));
    assert!(cannot(&d, "shop_products", json!({ "limit": 0 })).contains("1 or more"));
    can(&d, "shop_products", json!({ "limit": null, "search": null }));
    assert!(cannot(&d, "edit_shop_order", json!({ "action": "track", "lines": [{ "track": "1" }] })).contains("needs `id`"));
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
    let used: BTreeSet<&str> = [include_str!("goods.rs"), include_str!("orders.rs"), include_str!("people.rs"), include_str!("setup.rs"), include_str!("mod.rs")]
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
