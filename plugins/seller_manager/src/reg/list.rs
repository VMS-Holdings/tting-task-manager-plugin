//! Products that are already at Naver, to put at Coupang or to give a new detail page.
use crate::app::App;
use crate::db;
use crate::market::{Shop, text};
use crate::rpc::{Bad, Rpc, n, s, told, user};
use crate::stores;
use serde_json::{Value, json};
use std::collections::HashSet;

const PAGE: i64 = 100;

fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Names of everything at the seller's Coupang stores, and whether all of them could be read.
fn at_coupang(app: &App) -> Result<(HashSet<String>, bool), Bad> {
    let ids: Vec<i64> = stores::all(&app.db()?)?.iter().filter(|s| s.market == "coupang").map(|s| s.id).collect();
    let (mut names, mut whole) = (HashSet::new(), true);
    for id in ids {
        let (some, all) = match stores::open(app, id) {
            Ok((_, Shop::Coupang(c))) => c.names().unwrap_or_default(),
            _ => Default::default(),
        };
        names.extend(some.iter().map(|n| plain(n)));
        whole &= all;
    }
    Ok((names, whole))
}

fn naver_store<'a>(app: &'a App, args: &Value) -> Result<crate::market::naver::Naver<'a>, Bad> {
    match stores::open(app, n(args, "store"))?.1 {
        Shop::Naver(naver) => Ok(naver),
        Shop::Coupang(_) => Err(user("error.failed").into()),
    }
}

pub fn naver_products(app: &App, args: &Value) -> Rpc {
    told((|| {
        let page = n(args, "page").max(1);
        let v = naver_store(app, args)?.products(page, PAGE)?;
        let (there, whole) = at_coupang(app)?;
        let c = app.db()?;
        let moved: HashSet<String> = db::all(
            &c,
            "SELECT a.market_no FROM listings a JOIN listings b ON b.product_id = a.product_id JOIN stores s ON s.id = b.store_id WHERE a.store_id = ?1 AND s.market = 'coupang' AND b.state IN ('ok', 'wait', 'unsure') AND b.there <> 'gone'",
            [n(args, "store")],
            |r| r.get(0),
        )?
        .into_iter()
        .collect();
        let rows: Vec<Value> = v["contents"].as_array().into_iter().flatten().flat_map(|r| r["channelProducts"].as_array().into_iter().flatten().map(move |c| (r, c)))
            .map(|(r, p)| {
                let (no, name, price) = (text(&r["originProductNo"]), text(&p["name"]), p["salePrice"].as_i64().unwrap_or(0));
                let now = p["discountedPrice"].as_i64().filter(|d| *d > 0).unwrap_or(price);
                json!({ "no": no, "shop_no": text(&p["channelProductNo"]), "name": name, "price": now, "off": price - now, "image": text(&p["representativeImage"]["url"]), "category": text(&p["wholeCategoryName"]), "dup": moved.contains(&no) || there.contains(&plain(&name)) })
            })
            .collect();
        Ok(json!({ "ok": true, "rows": rows, "whole": whole, "more": v["totalElements"].as_i64().unwrap_or(0) > page * PAGE }))
    })())
}

/// What a buyer pays: a won or percent discount set on the product comes off, fractions of a won are dropped.
pub fn price_now(origin: &Value) -> i64 {
    let price = origin["salePrice"].as_i64().unwrap_or(0);
    let off = &origin["customerBenefit"]["immediateDiscountPolicy"]["discountMethod"];
    let value = off["value"].as_f64().unwrap_or(0.0);
    let cut = match off["unitType"].as_str() {
        Some("PERCENT") => (price as f64 * value / 100.0).floor() as i64,
        Some("WON") => value as i64,
        _ => 0,
    };
    (price - cut).max(0)
}

/// The price to set so that a buyer pays `pay` while the discount stays.
pub fn price_for(origin: &Value, pay: i64) -> i64 {
    let off = &origin["customerBenefit"]["immediateDiscountPolicy"]["discountMethod"];
    let value = off["value"].as_f64().unwrap_or(0.0);
    match off["unitType"].as_str() {
        Some("WON") => pay + value as i64,
        Some("PERCENT") if value > 0.0 && value < 100.0 => {
            // Naver takes prices in tens of won.
            let near = (pay as f64 * 10.0 / (100.0 - value)).round() as i64 * 10;
            let paid = |p: i64| price_now(&json!({ "salePrice": p, "customerBenefit": origin["customerBenefit"] }));
            (-2..=2).map(|n| near + n * 10).min_by_key(|p| (paid(*p) - pay).abs()).unwrap_or(near)
        }
        _ => pay,
    }
}

/// The most options worth reading: one more than any marketplace takes.
const OPTIONS: usize = 201;

type Row = (Vec<String>, i64, i64);

/// What buyers choose by, and each option as its names, extra price and stock, whichever of Naver's forms it is in.
fn options(info: &Value, stock: i64) -> (Vec<String>, Vec<Row>) {
    let on = |k: &str| info[k].as_array().into_iter().flatten().filter(|c| c["usable"] != false);
    let names = |c: &Value| (1..=4).map(|i| text(&c[format!("optionName{i}")])).filter(|n| !n.is_empty()).collect::<Vec<_>>();
    let rows = |k: &str| on(k).map(|c| (names(c), c["price"].as_i64().unwrap_or(0), c["stockQuantity"].as_i64().unwrap_or(0))).collect::<Vec<_>>();
    let made = rows("optionCombinations");
    if !made.is_empty() {
        return ((1..=4).map(|i| text(&info["optionCombinationGroupNames"][format!("optionGroupName{i}")])).filter(|g| !g.is_empty()).collect(), made);
    }
    let standard = rows("optionStandards");
    if !standard.is_empty() {
        return (info["standardOptionGroups"].as_array().into_iter().flatten().map(|g| text(&g["groupName"])).collect(), standard);
    }
    let mut groups: Vec<(String, Vec<String>)> = vec![];
    for c in on("optionSimple") {
        let (group, name) = (text(&c["groupName"]), text(&c["name"]));
        match groups.iter_mut().find(|g| g.0 == group) {
            Some(g) => g.1.push(name),
            None => groups.push((group, vec![name])),
        }
    }
    let mut all: Vec<Vec<String>> = if groups.is_empty() { vec![] } else { vec![vec![]] };
    for (_, values) in &groups {
        all = all.iter().flat_map(|a| values.iter().map(move |v| [a.as_slice(), std::slice::from_ref(v)].concat())).take(OPTIONS).collect();
    }
    (groups.into_iter().map(|g| g.0).collect(), all.into_iter().map(|a| (a, 0, stock)).collect())
}

/// One Naver product as a product here. Pictures are addresses the screen turns into photos.
pub fn naver_item(app: &App, args: &Value) -> Rpc {
    told((|| {
        let v = naver_store(app, args)?.origin(&s(args, "no"))?;
        let o = &v["originProduct"];
        let detail = &o["detailAttribute"];
        let info = &detail["optionInfo"];
        let stock = o["stockQuantity"].as_i64().unwrap_or(0);
        let (groups, rows) = options(info, stock);
        let two = groups.len() == 2 && rows.iter().all(|r| r.0.len() == 2);
        let several = groups.len() > 1 && !two;
        let options: Vec<Value> = rows
            .iter()
            .map(|(names, extra, stock)| {
                let (name, name2) = if two { (names[0].clone(), names[1].clone()) } else { (names.join(" / "), String::new()) };
                json!({ "name": name, "name2": name2, "extra": extra, "stock": stock })
            })
            .collect();
        let on = |v: &Value| v.as_array().into_iter().flatten().filter(|x| x["usable"] != false).cloned().collect::<Vec<_>>();
        let texts: Vec<String> = on(&info["optionCustom"]).iter().map(|t| text(&t["groupName"])).filter(|t| !t.is_empty()).collect();
        let extra = |e: &Value| json!({ "group": text(&e["groupName"]), "name": text(&e["name"]), "price": e["price"].as_i64().unwrap_or(0), "stock": e["stockQuantity"].as_i64().unwrap_or(0) });
        let extras: Vec<Value> = on(&detail["supplementProductInfo"]["supplementProducts"]).iter().map(extra).collect();
        let some = |v: &Value| v.as_array().is_some_and(|a| a.iter().any(|x| x["usable"] != false));
        let left_out: Vec<&str> = [(some(&detail["supplementProductInfo"]["supplementProducts"]), "extra"), (some(&info["optionCustom"]), "text"), (rows.len() > 1 && some(&info["optionSimple"]), "stock")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
        let tags: Vec<String> = detail["seoInfo"]["sellerTags"].as_array().into_iter().flatten().map(|t| text(&t["text"])).filter(|t| !t.is_empty()).collect();
        let images: Vec<String> = std::iter::once(&o["images"]["representativeImage"]).chain(o["images"]["optionalImages"].as_array().into_iter().flatten()).map(|i| text(&i["url"])).filter(|u| !u.is_empty()).collect();
        let origin = &detail["originAreaInfo"];
        let country = if text(&origin["originAreaCode"]).starts_with("00") { "국산".into() } else { text(&origin["content"]) };
        Ok(json!({
            "ok": true, "name": text(&o["name"]), "price": price_now(o), "stock": stock, "images": images, "html": text(&o["detailContent"]),
            "option_name": if several { "옵션".to_string() } else { groups.first().cloned().unwrap_or_default() }, "option_name2": if two { groups[1].as_str() } else { "" },
            "options": options, "texts": texts, "extras": extras, "brand": text(&detail["naverShoppingSearchInfo"]["brandName"]), "tags": tags, "left_out": left_out, "origin": country,
            "tax_free": detail["taxType"] == "DUTYFREE", "there": super::sale::at_naver(&v), "maker": text(&detail["naverShoppingSearchInfo"]["manufacturerName"]), "category": { "id": text(&o["leafCategoryId"]), "path": "" },
        }))
    })())
}

/// Delivery and service answers from the newest product at Naver, so the seller does not type them again.
pub fn learn(app: &App, args: &Value) -> Rpc {
    told((|| {
        let naver = naver_store(app, args)?;
        let newest = naver.products(1, 1)?;
        let no = text(&newest["contents"][0]["originProductNo"]);
        if no.is_empty() {
            return Ok(json!({ "ok": true, "seller": {} }));
        }
        let v = naver.origin(&no)?;
        let (o, ship) = (&v["originProduct"], &v["originProduct"]["deliveryInfo"]);
        let fee = &ship["deliveryFee"];
        Ok(json!({ "ok": true, "seller": {
            "tel": text(&o["detailAttribute"]["afterServiceInfo"]["afterServiceTelephoneNumber"]),
            "courier": text(&ship["deliveryCompany"]),
            "ship_fee": if fee["deliveryFeeType"] == "FREE" { json!(0) } else { fee["baseFee"].clone() },
            "free_over": fee["freeConditionalAmount"],
            "back_fee": ship["claimDeliveryInfo"]["returnDeliveryFee"],
        } }))
    })())
}
