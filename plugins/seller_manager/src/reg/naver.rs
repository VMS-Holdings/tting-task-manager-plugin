//! A product in the form Naver takes.
use super::{Numbers, Product, SEE_PAGE, Seller};
use crate::app::App;
use crate::market::naver::Naver;
use crate::market::text;
use crate::photos;
use crate::rpc::{Bad, Out, user};
use crate::stores::Store;
use serde_json::{Value, json};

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
        (b.options.iter().any(|o| o.name.trim().is_empty()), "error.need_option"),
        (b.cats.get(market).is_none_or(|c| c.id.is_empty()), "error.need_category"),
        (seller.tel.trim().is_empty(), "error.need_tel"),
        (seller.courier.is_empty() || seller.ship_fee.is_none() || seller.back_fee.is_none(), "error.need_ship"),
    ];
    missing.iter().find(|m| m.0).map_or(Ok(()), |m| Err(user(m.1)))
}

fn options(p: &Product) -> Option<Value> {
    let b = &p.body;
    let rows: Vec<Value> = b.options.iter().map(|o| json!({ "optionName1": o.name.trim(), "price": o.extra, "stockQuantity": o.stock, "usable": true })).collect();
    let group = if b.option_name.trim().is_empty() { "옵션" } else { b.option_name.trim() };
    (!rows.is_empty()).then(|| {
        json!({
            "useStockManagement": true, "optionCombinationSortType": "CREATE", "simpleOptionSortType": "CREATE",
            "optionCombinationGroupNames": { "optionGroupName1": group }, "optionCombinations": rows,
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

pub fn new(p: &Product, seller: &Seller, store: &Store, pictures: &Pictures) -> Out<Value> {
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
    Ok(json!({
        "originProduct": {
            "statusType": "SALE", "saleType": "NEW", "leafCategoryId": b.cats["naver"].id, "name": p.name,
            "detailContent": detail(p, &pictures.page), "images": images(&pictures.main), "salePrice": b.price, "stockQuantity": stock(p),
            "deliveryInfo": delivery(seller, store)?, "detailAttribute": detail_attribute,
        },
        "smartstoreChannelProduct": { "naverShoppingRegistration": true, "channelProductDisplayStatusType": "ON" },
    }))
}

fn images(urls: &[String]) -> Value {
    json!({ "representativeImage": { "url": urls[0] }, "optionalImages": urls[1..].iter().map(|u| json!({ "url": u })).collect::<Vec<_>>() })
}

/// The live product with what the seller changed here since `sent`. Everything else stays as the store has it.
pub fn changed(live: &Value, p: &Product, pictures: &Pictures, sent: &Numbers) -> Value {
    let mut out = live.clone();
    let (o, now) = (&mut out["originProduct"], Numbers::of(p, "naver"));
    if now.price("") != sent.price("") {
        // The price here is what a buyer pays, so a discount set at the store stays on top of it.
        o["salePrice"] = json!(super::list::price_for(o, p.body.price));
    }
    o["name"] = json!(p.name);
    o["images"] = images(&pictures.main);
    if !p.body.page.photos.is_empty() || p.body.html.is_empty() {
        o["detailContent"] = json!(detail(p, &pictures.page));
    }
    let known = o["detailAttribute"]["optionInfo"]["optionCombinations"].as_array().cloned().unwrap_or_default();
    // Combinations of two or more options are the store's to change, and so is their count.
    let single = known.iter().all(|k| k["optionName2"].as_str().unwrap_or_default().is_empty());
    match options(p) {
        None if known.is_empty() && now.stock("") != sent.stock("") => o["stockQuantity"] = json!(p.body.stock),
        Some(mut info) if single => {
            let rows = info["optionCombinations"].as_array_mut().into_iter().flatten();
            let mut total = 0;
            for row in rows {
                let name = text(&row["optionName1"]);
                if let Some(k) = known.iter().find(|k| k["optionName1"] == row["optionName1"] && !k["id"].is_null()) {
                    row["id"] = k["id"].clone();
                    if now.price(&name) == sent.price(&name) {
                        row["price"] = k["price"].clone();
                    }
                    if now.stock(&name) == sent.stock(&name) {
                        row["stockQuantity"] = k["stockQuantity"].clone();
                    }
                }
                total += row["stockQuantity"].as_i64().unwrap_or(0);
            }
            o["stockQuantity"] = json!(total);
            o["detailAttribute"]["optionInfo"] = info;
        }
        _ => {}
    }
    out
}
