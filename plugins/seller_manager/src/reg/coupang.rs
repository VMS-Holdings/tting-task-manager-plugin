//! A product in the form Coupang takes.
use super::naver::{Pictures, detail};
use super::{Choice, Numbers, Product, SEE_PAGE, Seller};
use crate::market::coupang::Coupang;
use crate::market::text;
use crate::rpc::{Bad, Out, user};
use crate::stores::Store;
use chrono::Local;
use serde_json::{Value, json};

const OPTIONS_MAX: usize = 200;
const IMAGES_MAX: usize = 10;
const DAYS: i64 = 2;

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

fn required(meta: &Value) -> Vec<&Value> {
    meta["attributes"].as_array().into_iter().flatten().filter(|a| a["required"] == "MANDATORY" && a["exposed"] == "EXPOSED").collect()
}

/// What a buyer chooses by, and the names nobody answered. The seller's option goes to the attribute it is named after, or to the only open one.
fn attributes(meta: &Value, p: &Product, option: Option<&Choice>) -> (Vec<Value>, Vec<String>) {
    let b = &p.body;
    let must = required(meta);
    let name = |a: &Value| text(&a["attributeTypeName"]);
    let answered = |name: &str| b.attrs.get(name).map(|v| v.trim()).filter(|v| !v.is_empty());
    let own = option.map(|_| {
        let title = b.option_name.trim();
        let named = must.iter().map(|a| name(a)).find(|n| !title.is_empty() && (n.contains(title) || title.contains(n.as_str())));
        let mut open = must.iter().map(|a| name(a)).filter(|n| answered(n).is_none() && !n.contains("수량"));
        named.or_else(|| open.next().filter(|_| open.next().is_none())).unwrap_or_else(|| if title.is_empty() { "옵션".into() } else { title.into() })
    });
    let value = |a: &Value| match option.filter(|_| own.as_ref() == Some(&name(a))) {
        Some(o) => Some(o.name.trim().to_string()),
        None => answered(&name(a)).map(String::from).or_else(|| name(a).contains("수량").then(|| "1개".into())),
    };
    let group = |a: &Value| Some(text(&a["groupNumber"])).filter(|g| !g.is_empty() && g != "NONE");
    // Of attributes in one group a single answer is enough.
    let settled = |a: &Value| group(a).is_some_and(|g| must.iter().any(|o| group(o).as_ref() == Some(&g) && value(o).is_some()));
    let mut out: Vec<Value> = must.iter().filter_map(|a| Some(json!({ "attributeTypeName": name(a), "attributeValueName": value(a)? }))).collect();
    let open = must.iter().filter(|a| value(a).is_none() && !settled(a)).map(|a| name(a)).collect();
    if let (Some(own), Some(o)) = (own, option)
        && !out.iter().any(|a| a["attributeTypeName"] == own.as_str())
    {
        out.push(json!({ "attributeTypeName": own, "attributeValueName": o.name.trim(), "exposed": "EXPOSED" }));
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
    required(meta).into_iter().filter(of).map(ask).collect()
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

/// The detail page as Coupang keeps it, the same for every option.
pub fn contents(p: &Product, pictures: &Pictures) -> Value {
    if p.body.page.photos.is_empty() {
        return json!([{ "contentsType": "TEXT", "contentDetails": [{ "content": detail(p, &pictures.page), "detailType": "TEXT" }] }]);
    }
    let pictures = pictures.page.iter().map(|u| json!({ "contentsType": "IMAGE_NO_SPACE", "contentDetails": [{ "content": u, "detailType": "IMAGE" }] }));
    json!(pictures.collect::<Vec<_>>())
}

fn items(meta: &Value, p: &Product, seller: &Seller, pictures: &Pictures) -> Out<Vec<Value>> {
    let b = &p.body;
    if b.options.len() > OPTIONS_MAX {
        return Err(user("error.many_options"));
    }
    let images: Vec<Value> = pictures.main.iter().take(IMAGES_MAX).enumerate().map(|(n, u)| json!({ "imageOrder": n, "imageType": if n == 0 { "REPRESENTATION" } else { "DETAIL" }, "vendorPath": u })).collect();
    let (notices, contents, base) = (notices(meta, p, seller), contents(p, pictures), p.price_at("coupang"));
    let one = |n: usize, option: Option<&Choice>| -> Out<Value> {
        let price = base + option.map_or(0, |o| o.cextra.unwrap_or(o.extra));
        let (attributes, open) = attributes(meta, p, option);
        if !open.is_empty() {
            return Err(user("error.need_attr"));
        }
        Ok(json!({
            "itemName": option.map_or(p.name.as_str(), |o| o.name.trim()), "originalPrice": price, "salePrice": price, "maximumBuyCount": option.map_or(b.stock, |o| o.stock),
            "maximumBuyForPerson": 0, "maximumBuyForPersonPeriod": 1, "outboundShippingTimeDay": DAYS, "unitCount": 1, "adultOnly": "EVERYONE", "taxType": "TAX",
            "parallelImported": "NOT_PARALLEL_IMPORTED", "overseasPurchased": "NOT_OVERSEAS_PURCHASED", "pccNeeded": false,
            "externalVendorSku": format!("{}-{n}", p.code()), "emptyBarcode": true, "emptyBarcodeReason": "상품확인불가_바코드없음사유",
            "certifications": [{ "certificationType": "NOT_REQUIRED", "certificationCode": "" }], "searchTags": [],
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
        "displayCategoryCode": number(category), "sellerProductName": p.name, "displayProductName": p.name, "generalProductName": p.name, "brand": "", "manufacture": p.body.maker.trim(),
        "vendorId": c.vendor, "vendorUserId": wing_id, "saleStartedAt": Local::now().format("%Y-%m-%dT00:00:00").to_string(), "saleEndedAt": "2099-01-01T23:59:59",
        "deliveryMethod": "SEQUENCIAL", "deliveryCompanyCode": seller.courier, "deliveryChargeType": if fee == 0 { "FREE" } else if over.is_some() { "CONDITIONAL_FREE" } else { "NOT_FREE" },
        "deliveryCharge": fee, "freeShipOverAmount": over.unwrap_or(0), "deliveryChargeOnReturn": back, "returnCharge": back, "remoteAreaDeliverable": "N", "unionDeliveryType": "UNION_DELIVERY",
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
pub fn again(live: &Value, mut new: Value, now: &Numbers, sent: &Numbers) -> (Value, Vec<Change>) {
    new["sellerProductId"] = live["sellerProductId"].clone();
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
        let (name, was) = (key(now, item), key(sent, o));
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
