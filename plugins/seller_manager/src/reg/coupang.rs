//! A product in the form Coupang takes.
use super::naver::{Pictures, detail};
use super::{Cert, Choice, Numbers, Product, SEE_PAGE, Seller};
use crate::market::coupang::Coupang;
use crate::market::text;
use crate::rpc::{Bad, Out, user};
use crate::stores::Store;
use chrono::Local;
use serde_json::{Value, json};

const OPTIONS_MAX: usize = 200;
const IMAGES_MAX: usize = 10;
const DAYS: i64 = 2;
const TAG_MAX: usize = 20;
const TAGS_MAX: usize = 20;
/// Letters all search words of a product may have together.
const TAGS_LETTERS: usize = 100;
const UNCERTIFIED: &str = "NOT_REQUIRED";
/// What Coupang wants as the brand of goods without one: https://developers.coupang.com/ko/api/products/product-creation?market=KR
const UNBRANDED: &str = "GENERIC";

/// Where returns go, as Coupang wants it repeated in every product.
fn return_place(c: &Coupang<'_>, code: &str) -> Result<Value, Bad> {
    let v = c.back_places()?;
    let rows = v["data"]["content"].as_array().or_else(|| v["content"].as_array()).cloned().unwrap_or_default();
    let place = rows.iter().find(|r| text(&r["returnCenterCode"]) == code).ok_or_else(|| user("error.need_place"))?;
    let at = place["placeAddresses"].as_array().and_then(|a| a.iter().find(|a| a["addressType"] == "ROADNAME").or(a.first())).cloned().unwrap_or_default();
    Ok(json!({
        "returnCenterCode": code, "returnChargeName": text(&place["shippingPlaceName"]), "companyContactNumber": text(&at["companyContactNumber"]),
        "returnZipCode": text(&at["returnZipCode"]), "returnAddress": text(&at["returnAddress"]), "returnAddressDetail": text(&at["returnAddressDetail"]),
    }))
}

fn notice_value(name: &str, p: &Product, seller: &Seller) -> String {
    let b = &p.body;
    if let Some(v) = b.notices.get(name).filter(|v| !v.trim().is_empty()) {
        return v.trim().into();
    }
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let known = if has(&["A/S", "소비자상담", "전화번호"]) {
        &seller.tel
    } else if has(&["제조국", "원산지"]) {
        &b.origin
    } else if has(&["제조자", "제조사"]) {
        &b.maker
    } else if has(&["품명"]) {
        &p.name
    } else {
        ""
    };
    if known.trim().is_empty() { SEE_PAGE.into() } else { known.trim().into() }
}

fn notices(meta: &Value, p: &Product, seller: &Seller) -> Vec<Value> {
    let kinds = meta["noticeCategories"].as_array().map(Vec::as_slice).unwrap_or_default();
    let Some(kind) = kinds.iter().find(|k| k["noticeCategoryName"] == p.body.notice_kind.as_str()).or(kinds.first()) else { return vec![] };
    let rows = kind["noticeCategoryDetailNames"].as_array().into_iter().flatten();
    rows.map(|d| {
        let name = text(&d["noticeCategoryDetailName"]);
        json!({ "noticeCategoryName": kind["noticeCategoryName"], "noticeCategoryDetailName": name, "content": notice_value(&name, p, seller) })
    })
    .collect()
}

fn choices(meta: &Value, must: bool) -> Vec<&Value> {
    meta["attributes"].as_array().into_iter().flatten().filter(|a| (a["required"] == "MANDATORY") == must && a["exposed"] == "EXPOSED").collect()
}

/// Whether it is about color or size, by any of the usual words.
fn plain_kind(s: &str) -> Option<usize> {
    [["색", "컬러", "칼라"], ["사이즈", "크기", "치수"]].iter().position(|words| words.iter().any(|w| s.contains(w)))
}

fn alike(title: &str, name: &str) -> bool {
    !title.is_empty() && (name.contains(title) || title.contains(name) || plain_kind(title).is_some_and(|k| plain_kind(name) == Some(k)))
}

/// What a buyer chooses by, and the names nobody answered. Each of the seller's options goes to the attribute it is named after. One whose name says little goes to the only open one.
fn attributes(meta: &Value, p: &Product, option: Option<&Choice>) -> (Vec<Value>, Vec<String>) {
    let b = &p.body;
    let (must, may) = (choices(meta, true), choices(meta, false));
    let name = |a: &Value| text(&a["attributeTypeName"]);
    let answered = |name: &str| b.attrs.get(name).map(|v| v.trim()).filter(|v| !v.is_empty());
    let chosen: Vec<(&str, &str, &str)> = option.map_or(vec![], |o| {
        let second = (b.option_name2.trim(), o.name2.trim(), "옵션2");
        std::iter::once((b.option_name.trim(), o.name.trim(), "옵션")).chain(b.two().then_some(second)).collect()
    });
    let mut own: Vec<Option<String>> = vec![];
    for (title, ..) in &chosen {
        let named = must.iter().chain(&may).map(|a| name(a)).find(|n| !own.contains(&Some(n.clone())) && alike(title, n));
        own.push(named);
    }
    let open: Vec<String> = must.iter().map(|a| name(a)).filter(|n| answered(n).is_none() && !n.contains("수량") && !own.contains(&Some(n.clone()))).collect();
    let lone = own.iter().zip(&chosen).filter(|(o, c)| o.is_none() && plain_kind(c.0).is_none()).count() == 1 && open.len() == 1;
    let own: Vec<(String, &str)> = own.into_iter().zip(&chosen).map(|(named, (title, value, plain))| (named.unwrap_or_else(|| if lone && plain_kind(title).is_none() { open[0].clone() } else if title.is_empty() { plain.to_string() } else { title.to_string() }), *value)).collect();
    let value = |a: &Value| match own.iter().find(|o| o.0 == name(a)) {
        Some(o) => Some(o.1.to_string()),
        None => answered(&name(a)).map(String::from).or_else(|| name(a).contains("수량").then(|| "1개".into())),
    };
    let group = |a: &Value| Some(text(&a["groupNumber"])).filter(|g| !g.is_empty() && g != "NONE");
    // Of attributes in one group a single answer is enough.
    let settled = |a: &Value| group(a).is_some_and(|g| must.iter().any(|o| group(o).as_ref() == Some(&g) && value(o).is_some()));
    let mut out: Vec<Value> = must.iter().filter_map(|a| Some(json!({ "attributeTypeName": name(a), "attributeValueName": value(a)? }))).collect();
    let open = must.iter().filter(|a| value(a).is_none() && !settled(a)).map(|a| name(a)).collect();
    for (own, value) in own {
        if !out.iter().any(|a| a["attributeTypeName"] == own.as_str()) {
            out.push(json!({ "attributeTypeName": own, "attributeValueName": value, "exposed": "EXPOSED" }));
        }
    }
    (out, open)
}

/// The questions only the seller can answer about this product, whether they did or not.
pub fn asks(meta: &Value, p: &Product) -> Vec<Value> {
    let mut blank = Product { id: p.id, name: p.name.clone(), body: p.body.clone(), made_at: p.made_at, changed_at: p.changed_at };
    blank.body.attrs.clear();
    let (_, open) = attributes(meta, &blank, p.body.options.first());
    let values = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().map(|v| if v.is_object() { text(&v["inputValue"]) } else { text(v) }).filter(|v| !v.is_empty()).collect() };
    let of = |a: &&Value| open.contains(&text(&a["attributeTypeName"]));
    let ask = |a: &Value| json!({ "name": text(&a["attributeTypeName"]), "values": if a["inputType"] == "SELECT" { values(&a["inputValues"]) } else { vec![] }, "units": values(&a["usableUnits"]), "group": text(&a["groupNumber"]) });
    choices(meta, true).into_iter().filter(of).map(ask).collect()
}

/// The notices the law wants, with what will be written unless the seller changes it.
pub fn notice_asks(meta: &Value, p: &Product, seller: &Seller) -> Vec<Value> {
    let kinds = meta["noticeCategories"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut blank = p.body.clone();
    blank.notices.clear();
    let blank = Product { id: p.id, name: p.name.clone(), body: blank, made_at: p.made_at, changed_at: p.changed_at };
    let row = |d: &Value| {
        let name = text(&d["noticeCategoryDetailName"]);
        json!({ "name": name, "value": notice_value(&name, &blank, seller) })
    };
    kinds.iter().map(|k| json!({ "kind": text(&k["noticeCategoryName"]), "rows": k["noticeCategoryDetailNames"].as_array().into_iter().flatten().map(row).collect::<Vec<_>>() })).collect()
}

pub fn cert_asks(meta: &Value) -> Vec<Value> {
    let known: Vec<&Value> = meta["certifications"].as_array().into_iter().flatten().filter(|c| c["certificationType"] != UNCERTIFIED).collect();
    let row = |c: &&Value| json!({ "id": text(&c["certificationType"]), "name": text(&c["name"]), "code": c["dataType"] == "CODE" });
    let must = known.iter().any(|c| c["required"] == "MANDATORY");
    if known.is_empty() { vec![] } else { vec![json!({ "kind": "coupang", "must": must, "known": known.iter().map(row).collect::<Vec<_>>() })] }
}

fn certificate(meta: &Value, p: &Product) -> Out<Value> {
    let asks = cert_asks(meta).pop().unwrap_or_default();
    let row = |kind: &str, code: &str| json!([{ "certificationType": kind, "certificationCode": code }]);
    let cert = p.body.certs.get("coupang").cloned().unwrap_or_default();
    match (cert, asks["known"].as_array().into_iter().flatten()) {
        (Cert { kind, .. }, _) if kind == "none" => Ok(row(UNCERTIFIED, "")),
        (Cert { kind, code }, mut known) => match known.find(|k| k["id"] == kind.as_str()) {
            Some(k) if k["code"] == true && code.trim().is_empty() => Err(user("error.need_cert")),
            Some(_) => Ok(row(&kind, code.trim())),
            None if asks["must"] == true => Err(user("error.need_cert")),
            None => Ok(row(UNCERTIFIED, "")),
        },
    }
}

/// The words that fit, in the seller's order. Those Coupang has already keep their place.
fn fitting(words: Vec<String>, there: &[String]) -> Vec<String> {
    let letters = |w: &String| w.chars().count();
    let mut used: usize = words.iter().filter(|w| there.contains(w)).map(letters).sum();
    let mut fits = |w: &String| {
        let new = if there.contains(w) { 0 } else { letters(w) };
        let ok = new == 0 || (new <= TAG_MAX && used + new <= TAGS_LETTERS);
        used += if ok { new } else { 0 };
        ok
    };
    words.into_iter().filter(|w| fits(w)).collect()
}

/// Words that did not fit. One that went before and was taken away at Coupang is not among them.
pub fn left_tags(form: &Value, now: &Numbers, sent: &Numbers) -> Vec<String> {
    let went = |w: &String| form["items"].as_array().into_iter().flatten().flat_map(|i| i["searchTags"].as_array().into_iter().flatten()).any(|t| t == w.as_str());
    now.tags.iter().filter(|w| !went(w) && !sent.tags.contains(w)).cloned().collect()
}

/// Coupang takes a brand without spaces and marks.
fn brand(p: &Product) -> String {
    Some(p.body.brand.chars().filter(|c| c.is_alphanumeric()).collect::<String>()).filter(|b| !b.is_empty()).unwrap_or_else(|| UNBRANDED.into())
}

/// The detail page as Coupang keeps it, the same for every option.
pub fn contents(p: &Product, pictures: &Pictures) -> Value {
    if p.body.page.photos.is_empty() {
        return json!([{ "contentsType": "TEXT", "contentDetails": [{ "content": detail(p, pictures), "detailType": "TEXT" }] }]);
    }
    let pictures = pictures.page.iter().chain(&pictures.notice).map(|u| json!({ "contentsType": "IMAGE_NO_SPACE", "contentDetails": [{ "content": u, "detailType": "IMAGE" }] }));
    json!(pictures.collect::<Vec<_>>())
}

/// EAN, UPC and GTIN numbers end in a digit made from the others.
pub fn is_barcode(s: &str) -> bool {
    let digits: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    let sum: u32 = digits.iter().rev().enumerate().map(|(n, d)| if n.is_multiple_of(2) { *d } else { d * 3 }).sum();
    [8, 12, 13, 14].contains(&s.chars().count()) && digits.len() == s.chars().count() && sum.is_multiple_of(10)
}

fn items(meta: &Value, p: &Product, seller: &Seller, pictures: &Pictures) -> Out<Vec<Value>> {
    let b = &p.body;
    if b.options.len() > OPTIONS_MAX {
        return Err(user("error.many_options"));
    }
    let images: Vec<Value> = pictures.main.iter().take(IMAGES_MAX).enumerate().map(|(n, u)| json!({ "imageOrder": n, "imageType": if n == 0 { "REPRESENTATION" } else { "DETAIL" }, "vendorPath": u })).collect();
    let (notices, contents, base) = (notices(meta, p, seller), contents(p, pictures), p.price_at("coupang"));
    let (certificate, tags, days) = (certificate(meta, p)?, fitting(p.body.words(), &[]), seller.ship_days.unwrap_or(DAYS).max(1));
    let one = |n: usize, option: Option<&Choice>| -> Out<Value> {
        let price = base + option.map_or(0, |o| o.cextra.unwrap_or(o.extra));
        let (attributes, open) = attributes(meta, p, option);
        if !open.is_empty() {
            return Err(user("error.need_attr"));
        }
        let barcode = option.map_or(&b.barcode, |o| &o.barcode).trim();
        if !barcode.is_empty() && !is_barcode(barcode) {
            return Err(user("error.barcode"));
        }
        Ok(json!({
            "itemName": option.map_or(p.name.clone(), Choice::full), "originalPrice": price, "salePrice": price, "maximumBuyCount": option.map_or(b.stock, |o| o.stock),
            "maximumBuyForPerson": 0, "maximumBuyForPersonPeriod": 1, "outboundShippingTimeDay": days, "unitCount": 1, "adultOnly": "EVERYONE", "taxType": if b.tax_free == Some(true) { "FREE" } else { "TAX" },
            "parallelImported": "NOT_PARALLEL_IMPORTED", "overseasPurchased": "NOT_OVERSEAS_PURCHASED", "pccNeeded": false,
            "externalVendorSku": format!("{}-{n}", p.code()), "barcode": barcode, "emptyBarcode": barcode.is_empty(), "emptyBarcodeReason": if barcode.is_empty() { "상품확인불가_바코드없음사유" } else { "" },
            "certifications": certificate, "searchTags": tags,
            "images": images, "notices": notices, "attributes": attributes, "contents": contents, "offerCondition": "NEW", "offerDescription": "",
        }))
    };
    if b.options.is_empty() { Ok(vec![one(0, None)?]) } else { b.options.iter().enumerate().map(|(n, o)| one(n, Some(o))).collect() }
}

pub fn new(c: &Coupang<'_>, p: &Product, seller: &Seller, store: &Store, pictures: &Pictures) -> Result<Value, Bad> {
    let wing_id = seller.wing_id(store.id);
    if wing_id.is_empty() {
        return Err(user("error.need_wing").into());
    }
    let category = &p.body.cats["coupang"].id;
    let meta = c.meta(category)?;
    let (fee, back) = (seller.ship_fee.unwrap_or(0), seller.back_fee.unwrap_or(0));
    let over = seller.free_over.filter(|f| *f > 0 && fee > 0);
    let number = |s: &str| s.parse::<i64>().map_or(json!(s), |n| json!(n));
    let ship = seller.place(store, "ship")?;
    let mut out = json!({
        "displayCategoryCode": number(category), "sellerProductName": p.name, "displayProductName": p.name, "generalProductName": p.name, "brand": brand(p), "manufacture": p.body.maker.trim(),
        "vendorId": c.vendor, "vendorUserId": wing_id, "saleStartedAt": Local::now().format("%Y-%m-%dT00:00:00").to_string(), "saleEndedAt": "2099-01-01T23:59:59",
        "deliveryMethod": "SEQUENCIAL", "deliveryCompanyCode": seller.courier, "deliveryChargeType": if fee == 0 { "FREE" } else if over.is_some() { "CONDITIONAL_FREE" } else { "NOT_FREE" },
        "deliveryCharge": fee, "freeShipOverAmount": over.unwrap_or(0),
        // The first delivery is charged on a return only when it was free: https://developers.coupang.com/attachments/360054636091-d76aeed8.pdf
        "deliveryChargeOnReturn": if fee == 0 { back } else { 0 }, "returnCharge": back, "remoteAreaDeliverable": if seller.remote == Some(true) { "Y" } else { "N" }, "unionDeliveryType": "UNION_DELIVERY",
        "outboundShippingPlaceCode": number(&ship), "requested": true, "requiredDocuments": [], "extraInfoMessage": "", "bundleInfo": { "bundleType": "SINGLE" },
        "items": items(&meta, p, seller, pictures)?,
    });
    for (k, v) in return_place(c, &seller.place(store, "back")?)?.as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    Ok(out)
}

/// A price or a count to set on an item that is on sale: its number, `prices` or `quantities`, and the value.
pub type Change = (String, &'static str, i64);

/// The new form under the product's old number: each option keeps the number Coupang gave it. With it, what the seller changed since `sent`.
pub fn again(live: &Value, mut new: Value, p: &Product, now: &Numbers, sent: &Numbers) -> (Value, Vec<Change>) {
    new["sellerProductId"] = live["sellerProductId"].clone();
    for k in ["brand", "brandId"].into_iter().filter(|k| now.brand == sent.brand && !text(&live[*k]).is_empty()) {
        new[k] = live[k].clone();
    }
    if now.remote == sent.remote && live["remoteAreaDeliverable"].is_string() {
        new["remoteAreaDeliverable"] = live["remoteAreaDeliverable"].clone();
    }
    let old = live["items"].as_array().cloned().unwrap_or_default();
    let mut items = new["items"].as_array().cloned().unwrap_or_default();
    let mut of: Vec<Option<usize>> = items.iter().map(|i| old.iter().position(|o| o["itemName"] == i["itemName"])).collect();
    // As many options as before: one without its old name was renamed.
    if items.len() == old.len() {
        for n in 0..items.len() {
            let same = old.iter().position(|o| o["externalVendorSku"] == items[n]["externalVendorSku"]);
            if of[n].is_none() && same.is_some_and(|at| !of.contains(&Some(at))) {
                of[n] = same;
            }
        }
    }
    let codes: Vec<String> = old.iter().map(|o| text(&o["externalVendorSku"])).collect();
    let mut free = old.len().max(items.len())..;
    // Without options the one item has the product's own numbers.
    let key = |n: &Numbers, item: &Value| Some(text(&item["itemName"])).filter(|name| n.price(name).is_some()).unwrap_or_default();
    let mut changes = vec![];
    for (item, at) in items.iter_mut().zip(of) {
        let Some(o) = at.map(|at| &old[at]) else {
            let own = text(&item["externalVendorSku"]);
            let stem = own.rsplit_once('-').map_or(own.as_str(), |s| s.0).to_string();
            if codes.contains(&own) {
                let code = free.by_ref().map(|n| format!("{stem}-{n}")).find(|c| !codes.contains(c)).unwrap_or(own);
                item["externalVendorSku"] = json!(code);
            }
            continue;
        };
        for k in ["sellerProductItemId", "vendorItemId", "externalVendorSku"] {
            if !o[k].is_null() {
                item[k] = o[k].clone();
            }
        }
        if let Some(old) = o["searchTags"].as_array() {
            let old: Vec<String> = old.iter().map(text).collect();
            item["searchTags"] = if now.tags == sent.tags { json!(old) } else { json!(fitting(super::merged(&old, &p.body.words(), &sent.tags, TAGS_MAX), &old)) };
        }
        let (name, was) = (key(now, item), key(sent, o));
        // Not changed here since: what was set at Coupang stays.
        let kept = [(true, ["parallelImported", "overseasPurchased", "pccNeeded"].as_slice()), (now.tax == sent.tax, &["taxType"]), (now.barcode(&name) == sent.barcode(&was), &["barcode", "emptyBarcode", "emptyBarcodeReason"])];
        for k in kept.iter().filter(|k| k.0).flat_map(|k| k.1).filter(|k| !o[**k].is_null()) {
            item[*k] = o[*k].clone();
        }
        if o["certifications"].is_array() && p.body.certs.get("coupang").is_none_or(|c| c.kind.is_empty()) {
            item["certifications"] = o["certifications"].clone();
        }
        let id = text(&o["vendorItemId"]);
        for (same, what, keys) in [(now.whole(&name) == sent.whole(&was), "prices", ["salePrice", "originalPrice"].as_slice()), (now.stock(&name) == sent.stock(&was), "quantities", &["maximumBuyCount"])] {
            if !same && !id.is_empty() {
                changes.push((id.clone(), what, item[keys[0]].as_i64().unwrap_or(0)));
            }
            for k in keys.iter().filter(|k| same && !o[**k].is_null()) {
                item[*k] = o[*k].clone();
            }
        }
    }
    new["items"] = json!(items);
    (new, changes)
}
