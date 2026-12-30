//! A product in the form Naver takes.
use super::{Numbers, Product, SEE_PAGE, Seller};
use crate::app::App;
use crate::market::naver::Naver;
use crate::market::text;
use crate::photos;
use crate::rpc::{Bad, Out, user};
use crate::stores::Store;
use serde_json::{Value, json};
use std::collections::HashSet;

/// Letters Naver takes in no product name. https://github.com/commerce-api-naver/commerce-api/discussions/4104
const NAME_NOT: [char; 6] = ['\\', '*', '?', '"', '<', '>'];
const NOTICE_MAX: usize = 50;

/// Text as it stands in a page.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The detail page: pictures made here, or the page it already had, or the plain description.
pub fn detail(p: &Product, pictures: &[String]) -> String {
    let words = escape(p.body.desc.trim()).replace('\n', "<br>");
    let words = if words.is_empty() { String::new() } else { format!("<p style=\"text-align:center;font-size:16px;line-height:1.7\">{words}</p>") };
    if p.body.page.photos.is_empty() && !p.body.html.is_empty() {
        return p.body.html.clone();
    }
    let pictures: String = pictures.iter().map(|u| format!("<img src=\"{u}\" style=\"display:block;max-width:100%;margin:0 auto\">")).collect();
    format!("<div style=\"text-align:center\">{pictures}</div>{words}")
}

/// Addresses for the product's own pictures and for its detail page.
pub struct Pictures {
    pub main: Vec<String>,
    pub page: Vec<String>,
}

pub fn pictures(app: &App, naver: &Naver<'_>, p: &Product) -> Result<Pictures, Bad> {
    if p.body.photos.is_empty() {
        return Err(user("error.need_photo").into());
    }
    let main = photos::urls(app, naver, &p.body.photos[..p.body.photos.len().min(10)])?;
    let page = if p.body.page.photos.is_empty() { main.clone() } else { photos::urls(app, naver, &p.body.page.photos)? };
    Ok(Pictures { main, page })
}

/// Answers every product needs, whatever the store.
pub fn ready(p: &Product, seller: &Seller, market: &str) -> Out<()> {
    let b = &p.body;
    let missing = [
        (p.name.is_empty(), "error.need_name"),
        (market == "naver" && p.name.contains(NAME_NOT), "error.name_letters"),
        (p.price_at(market) <= 0, "error.need_price"),
        (b.origin.trim().is_empty(), "error.need_origin"),
        (b.options.is_empty() && b.stock <= 0, "error.need_stock"),
        (b.options.iter().any(|o| o.name.trim().is_empty() || (b.two() && o.name2.trim().is_empty())) || b.options.iter().map(|o| o.full()).collect::<HashSet<_>>().len() < b.options.len(), "error.need_option"),
        // https://github.com/commerce-api-naver/commerce-api/discussions/2460
        (market == "naver" && !b.options.is_empty() && !b.options.iter().any(|o| o.extra == 0 && o.stock > 0), "error.need_base_option"),
        (b.cats.get(market).is_none_or(|c| c.id.is_empty()), "error.need_category"),
        (seller.tel.trim().is_empty(), "error.need_tel"),
        (seller.courier.is_empty() || seller.ship_fee.is_none() || seller.back_fee.is_none(), "error.need_ship"),
    ];
    missing.iter().find(|m| m.0).map_or(Ok(()), |m| Err(user(m.1)))
}

fn options(p: &Product) -> Option<Value> {
    let b = &p.body;
    let two = b.two();
    let row = |o: &super::Choice| {
        let mut row = json!({ "optionName1": o.name.trim(), "price": o.extra, "stockQuantity": o.stock, "usable": true });
        if two {
            row["optionName2"] = json!(o.name2.trim());
        }
        row
    };
    let groups: serde_json::Map<String, Value> = b.by().into_iter().enumerate().map(|(i, name)| (format!("optionGroupName{}", i + 1), json!(name))).collect();
    (!b.options.is_empty()).then(|| {
        json!({
            "useStockManagement": true, "optionCombinationSortType": "CREATE", "simpleOptionSortType": "CREATE",
            "optionCombinationGroupNames": groups, "optionCombinations": b.options.iter().map(row).collect::<Vec<_>>(),
        })
    })
}

fn stock(p: &Product) -> i64 {
    if p.body.options.is_empty() { p.body.stock } else { p.body.options.iter().map(|o| o.stock).sum() }
}

fn delivery(seller: &Seller, store: &Store) -> Out<Value> {
    let (fee, back) = (seller.ship_fee.unwrap_or(0), seller.back_fee.unwrap_or(0));
    let mut fees = match (fee, seller.free_over.filter(|f| *f > 0)) {
        (0, _) => json!({ "deliveryFeeType": "FREE" }),
        (_, Some(over)) => json!({ "deliveryFeeType": "CONDITIONAL_FREE", "baseFee": fee, "freeConditionalAmount": over }),
        _ => json!({ "deliveryFeeType": "PAID", "baseFee": fee }),
    };
    if fee > 0 {
        fees["deliveryFeePayType"] = json!("PREPAID");
    }
    let number = |what| seller.place(store, what).map(|c| c.parse::<i64>().map_or(json!(c), |n| json!(n)));
    Ok(json!({
        "deliveryType": "DELIVERY", "deliveryAttributeType": "NORMAL", "deliveryCompany": seller.courier, "deliveryFee": fees,
        "claimDeliveryInfo": { "returnDeliveryFee": back, "exchangeDeliveryFee": back * 2, "shippingAddressId": number("ship")?, "returnAddressId": number("back")? },
    }))
}

/// What a category wants certified. https://github.com/commerce-api-naver/commerce-api/discussions/704
const CERTS: [(&str, &str); 4] = [
    ("KC_CERTIFICATION", "kcCertifiedProductExclusionYn"),
    ("CHILD_CERTIFICATION", "childCertifiedProductExclusionYn"),
    ("GREEN_PRODUCTS", "greenCertifiedProductExclusionYn"),
    ("CHEMICAL_CERTIFICATION", "chemicalCertifiedProductExclusionYn"),
];

fn wanted(category: &Value) -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    let kinds = category["exceptionalCategories"].clone();
    CERTS.iter().filter(move |c| kinds.as_array().is_some_and(|k| k.iter().any(|k| k == c.0)))
}

fn certificates(category: &Value, kind: &str) -> Vec<Value> {
    let rows = category["certificationInfos"].as_array().into_iter().flatten();
    rows.filter(|c| c["kindTypes"].as_array().is_some_and(|k| k.iter().any(|k| k == kind))).map(|c| json!({ "id": text(&c["id"]), "name": text(&c["name"]), "code": true })).collect()
}

pub fn cert_asks(category: &Value) -> Vec<Value> {
    wanted(category).map(|(kind, _)| json!({ "kind": kind, "must": true, "known": certificates(category, kind) })).collect()
}

fn certify(detail: &mut Value, category: &Value, p: &Product) -> Out<()> {
    let (mut held, mut free) = (vec![], json!({}));
    for (kind, field) in wanted(category) {
        let cert = p.body.certs.get(*kind).filter(|c| !c.kind.is_empty()).ok_or_else(|| user("error.need_cert"))?;
        let none = cert.kind == "none";
        // Only this one is written as letters.
        free[*field] = if *kind == "KC_CERTIFICATION" { json!(if none { "TRUE" } else { "FALSE" }) } else { json!(none) };
        if none {
            continue;
        }
        let known = certificates(category, kind).iter().any(|c| c["id"] == cert.kind.as_str());
        let id = cert.kind.parse::<i64>().ok().filter(|_| known && !cert.code.trim().is_empty()).ok_or_else(|| user("error.need_cert"))?;
        held.push(json!({ "certificationInfoId": id, "certificationKindType": kind, "certificationNumber": cert.code.trim() }));
        if *kind == "CHILD_CERTIFICATION" {
            detail["naverShoppingSearchInfo"]["modelName"] = json!(p.name);
        }
    }
    if free.as_object().is_some_and(|f| !f.is_empty()) {
        detail["certificationTargetExcludeContent"] = free;
    }
    if !held.is_empty() {
        detail["productCertificationInfos"] = json!(held);
    }
    Ok(())
}

fn tags(p: &Product) -> Option<Value> {
    Some(p.body.words()).filter(|t| !t.is_empty()).map(|t| t.iter().map(|t| json!({ "text": t })).collect())
}

pub fn new(p: &Product, seller: &Seller, store: &Store, pictures: &Pictures, category: &Value) -> Out<Value> {
    let b = &p.body;
    let notice_name: String = p.name.chars().take(NOTICE_MAX).collect();
    let maker = if b.maker.trim().is_empty() { SEE_PAGE } else { b.maker.trim() };
    let mut detail_attribute = json!({
        "afterServiceInfo": { "afterServiceTelephoneNumber": seller.tel.trim(), "afterServiceGuideContent": format!("문의 {}", seller.tel.trim()) },
        // 04: the seller's own words. The other codes want a region from Naver's list.
        "originAreaInfo": { "originAreaCode": "04", "content": b.origin.trim() },
        "sellerCodeInfo": { "sellerManagementCode": p.code() },
        "minorPurchasable": true,
        "productInfoProvidedNotice": { "productInfoProvidedNoticeType": "ETC", "etc": {
            "returnCostReason": "0", "noRefundReason": "0", "qualityAssuranceStandard": "0", "compensationProcedure": "0", "troubleShootingContents": "0",
            "itemName": notice_name, "modelName": notice_name, "manufacturer": maker, "afterServiceDirector": seller.tel.trim(),
        } },
    });
    if let Some(o) = options(p) {
        detail_attribute["optionInfo"] = o;
    }
    if b.tax_free == Some(true) {
        detail_attribute["taxType"] = json!("DUTYFREE");
    }
    if let Some(t) = tags(p) {
        detail_attribute["seoInfo"] = json!({ "sellerTags": t });
    }
    certify(&mut detail_attribute, category, p)?;
    Ok(json!({
        "originProduct": {
            "statusType": "SALE", "saleType": "NEW", "leafCategoryId": b.cats["naver"].id, "name": p.name,
            "detailContent": detail(p, &pictures.page), "images": images(&pictures.main), "salePrice": b.price, "stockQuantity": stock(p),
            "deliveryInfo": delivery(seller, store)?, "detailAttribute": detail_attribute,
        },
        "smartstoreChannelProduct": { "naverShoppingRegistration": true, "channelProductDisplayStatusType": "ON" },
    }))
}

fn joined(row: &Value) -> String {
    (1..=4).map(|i| text(&row[format!("optionName{i}")])).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" / ")
}

fn axes(row: &Value) -> usize {
    (1..=4).filter(|i| !text(&row[format!("optionName{i}")]).is_empty()).count()
}

/// Puts into the store's options what was changed here since `sent`. The rest stays as the store has it, and a change that has no place there is refused rather than dropped.
fn merge(o: &mut Value, p: &Product, now: &Numbers, sent: &Numbers) -> Out<()> {
    let mut info = o["detailAttribute"]["optionInfo"].clone();
    let list = |k: &str| info[k].as_array().cloned().unwrap_or_default();
    let (known, standard, simple) = (list("optionCombinations"), list("optionStandards"), !list("optionSimple").is_empty());
    let (depth, plain) = (known.iter().map(axes).max().unwrap_or(0), known.is_empty() && standard.is_empty());
    let (no_place, gone) = (|| user("error.store_options"), || user("error.option_gone"));
    let edited = |name: &str| now.price(name) != sent.price(name) || now.stock(name) != sent.stock(name);
    let write = |row: &mut Value, name: &str| {
        for (k, new, old) in [("price", now.price(name), sent.price(name)), ("stockQuantity", now.stock(name), sent.stock(name))] {
            if new != old {
                row[k] = json!(new);
            }
        }
    };
    let total = |rows: &[Value]| rows.iter().filter(|r| r["usable"] != false).filter_map(|r| r["stockQuantity"].as_i64()).sum::<i64>();
    let renamed: Vec<(String, &String)> = now.by.iter().enumerate().filter(|(i, name)| sent.by.get(*i) != Some(*name)).map(|(i, name)| (format!("optionGroupName{}", i + 1), name)).collect();
    let (names, same) = (now.options(), now.options() == sent.options() && now.depth() == sent.depth());
    if names.is_empty() {
        match (plain && (same || !simple), now.stock("") != sent.stock("") || !same) {
            (true, true) => o["stockQuantity"] = json!(p.body.stock),
            (false, true) => return Err(user("error.store_stock")),
            _ => {}
        }
        return Ok(());
    }
    if same {
        let edits: Vec<&str> = names.into_iter().filter(|name| edited(name)).collect();
        if simple && !edits.is_empty() {
            // Naver counts one stock for all of these.
            let left: HashSet<i64> = p.body.options.iter().map(|o| o.stock).collect();
            if left.len() > 1 || edits.iter().any(|name| now.price(name) != sent.price(name)) {
                return Err(no_place());
            }
            o["stockQuantity"] = json!(p.body.options[0].stock);
        } else if !edits.is_empty() {
            let (form, mut rows) = if standard.is_empty() { ("optionCombinations", known) } else { ("optionStandards", standard) };
            for name in edits {
                if form == "optionStandards" && now.price(name) != sent.price(name) {
                    return Err(no_place());
                }
                write(rows.iter_mut().find(|r| joined(r) == name).ok_or_else(gone)?, name);
            }
            o["stockQuantity"] = json!(total(&rows));
            info[form] = json!(rows);
        }
        if !renamed.is_empty() && depth == now.by.len() {
            renamed.iter().for_each(|(k, name)| info["optionCombinationGroupNames"][k] = json!(name));
        } else if !renamed.is_empty() && !sent.by.is_empty() {
            return Err(no_place());
        }
        if !info.is_null() {
            o["detailAttribute"]["optionInfo"] = info;
        }
        return Ok(());
    }
    let together = depth == now.depth();
    if simple || !standard.is_empty() || !(known.is_empty() || together || depth == sent.depth()) {
        return Err(no_place());
    }
    let new_there = |k: &&Value| !sent.is_empty() && now.stock(&joined(k)).is_none() && sent.stock(&joined(k)).is_none();
    if !together && known.iter().any(|k| k["usable"] != false && new_there(&k)) {
        return Err(no_place());
    }
    let mut new = options(p).unwrap_or_default();
    let mut rows = vec![];
    for own in new["optionCombinations"].as_array().into_iter().flatten() {
        let name = joined(own);
        match known.iter().find(|k| joined(k) == name) {
            Some(k) => {
                let mut row = if together { k.clone() } else { own.clone() };
                if together {
                    write(&mut row, &name);
                } else {
                    let kept = [("price", now.price(&name) == sent.price(&name)), ("stockQuantity", now.stock(&name) == sent.stock(&name))];
                    kept.iter().filter(|(_, same)| *same).for_each(|(what, _)| row[*what] = k[*what].clone());
                }
                // On sale there and new here: it was renamed to match, so what sold there counts.
                if !sent.is_empty() && sent.stock(&name).is_none() {
                    if k["usable"] != false {
                        row["stockQuantity"] = k["stockQuantity"].clone();
                    }
                    row["usable"] = json!(true);
                }
                rows.push(row);
            }
            None if together && sent.stock(&name).is_some() && !edited(&name) => {}
            None if together && sent.stock(&name).is_some() => return Err(gone()),
            None => rows.push(own.clone()),
        }
    }
    rows.extend(known.iter().filter(|k| together && new_there(k)).cloned());
    if rows.is_empty() {
        return Err(gone());
    }
    o["stockQuantity"] = json!(total(&rows));
    new["optionCombinations"] = json!(rows);
    if together {
        new["optionCombinationGroupNames"] = info["optionCombinationGroupNames"].clone();
        renamed.iter().for_each(|(k, name)| new["optionCombinationGroupNames"][k] = json!(name));
    }
    for (k, v) in new.as_object().into_iter().flatten() {
        info[k] = v.clone();
    }
    o["detailAttribute"]["optionInfo"] = info;
    Ok(())
}

fn images(urls: &[String]) -> Value {
    json!({ "representativeImage": { "url": urls[0] }, "optionalImages": urls[1..].iter().map(|u| json!({ "url": u })).collect::<Vec<_>>() })
}

/// The live product with what the seller changed here since `sent`. Everything else stays as the store has it.
pub fn changed(live: &Value, p: &Product, pictures: &Pictures, sent: &Numbers) -> Out<Value> {
    let mut out = live.clone();
    let (o, now) = (&mut out["originProduct"], Numbers::of(p, "naver"));
    if now.price("") != sent.price("") {
        // The price here is what a buyer pays, so a discount set at the store stays on top of it.
        o["salePrice"] = json!(super::list::price_for(o, p.body.price));
    }
    o["name"] = json!(p.name);
    if let Some(free) = now.tax.filter(|_| now.tax != sent.tax) {
        o["detailAttribute"]["taxType"] = json!(if free { "DUTYFREE" } else { "TAX" });
    }
    o["images"] = images(&pictures.main);
    if !p.body.page.photos.is_empty() || p.body.html.is_empty() {
        o["detailContent"] = json!(detail(p, &pictures.page));
    }
    if now.tags != sent.tags {
        let old = o["detailAttribute"]["seoInfo"]["sellerTags"].as_array().cloned().unwrap_or_default();
        let words = super::merged(&old.iter().map(|t| text(&t["text"])).collect::<Vec<_>>(), &now.tags, &sent.tags, super::TAGS_MAX);
        let tag = |w: &String| old.iter().find(|t| t["text"] == w.as_str()).cloned().unwrap_or_else(|| json!({ "text": w }));
        o["detailAttribute"]["seoInfo"]["sellerTags"] = words.iter().map(tag).collect();
    }
    merge(o, p, &now, sent)?;
    Ok(out)
}
