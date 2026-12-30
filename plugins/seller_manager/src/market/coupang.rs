//! Coupang Open API with the keys a seller issues in WING. https://developers.coupangcorp.com/hc/ko
use super::{Place, Places, Seen, Trouble, Why, common, joined, patient, text};
use crate::net::{Body, Http, Req, Resp};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::Value;
use sha2::Sha256;

const API: &str = "https://api-gateway.coupang.com";
const PAGE: &str = "pageNum=1&pageSize=50";

/// `date` is UTC `yyMMddTHHmmssZ`; the message is the date, the method, the path and the query without its `?`.
pub fn sign(secret: &str, date: &str, method: &str, path: &str, query: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(format!("{date}{method}{path}{query}").as_bytes());
    mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

fn told(v: &Value, message: &str) -> String {
    let message = message.trim_start_matches("[]").trim_start_matches(['.', ' ']);
    let mut rows: Vec<String> = vec![];
    for a in v["errorItems"].as_array().into_iter().flatten().flat_map(|i| i["itemAttributes"].as_array().into_iter().flatten()) {
        let row = format!("{}: {}", text(&a["attributeTypeName"]), text(&a["message"]));
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        rows.push(text(&v["details"]));
    }
    std::iter::once(message.to_string()).chain(rows).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn trouble(r: &Resp) -> Trouble {
    let v = r.json();
    let v = if v["data"]["code"] == "ERROR" { &v["data"] } else { &v };
    let words = text(&v["message"]);
    if let Some(t) = common(r, &words) {
        return t;
    }
    if words.is_empty() {
        return Trouble::new(Why::Market, "");
    }
    let low = words.to_lowercase();
    let why = if low.contains("ip address") || (low.contains("ip") && low.contains("not allowed")) {
        Why::Ip
    } else if low.contains("expired") && (low.contains("signature") || low.contains("date")) {
        Why::Clock
    } else if low.contains("signature") {
        Why::Secret
    } else if low.contains("vendor") {
        Why::Vendor
    } else if r.status == 401 {
        Why::Key
    } else if r.status == 403 {
        Why::Denied
    } else if (200..500).contains(&r.status) {
        Why::Refused
    } else {
        Why::Market
    };
    Trouble::new(why, &told(v, &words))
}

fn read(r: Resp) -> Result<Value, Trouble> {
    let v = r.json();
    if (200..=299).contains(&r.status) && v.is_null() {
        return Err(Trouble { maybe: true, ..trouble(&r) });
    }
    if !(200..=299).contains(&r.status) || v["code"] == "ERROR" || v["data"]["code"] == "ERROR" { Err(trouble(&r)) } else { Ok(v) }
}

fn places(v: &Value, code: &str) -> Vec<Place> {
    let rows = v["content"].as_array().or_else(|| v["data"]["content"].as_array());
    rows.into_iter()
        .flatten()
        .filter(|r| r["usable"] != false)
        .map(|r| {
            let at = &r["placeAddresses"][0];
            Place { code: text(&r[code]), name: text(&r["shippingPlaceName"]), address: joined(&[&at["returnAddress"], &at["returnAddressDetail"]]) }
        })
        .collect()
}

pub fn look(http: &dyn Http, vendor: &str, access: &str, secret: &str) -> Result<Seen, Trouble> {
    let c = Coupang::open(http, vendor, access, secret)?;
    let (ship, back) = (c.ship_places()?, c.back_places()?);
    Ok(Seen { name: None, places: Some(Places { ship: places(&ship, "outboundShippingPlaceCode"), back: places(&back, "returnCenterCode") }) })
}

const SELLER: &str = "/v2/providers/seller_api/apis/api/v1/marketplace";

pub struct Coupang<'a> {
    http: &'a dyn Http,
    pub vendor: String,
    access: String,
    secret: String,
}

impl<'a> Coupang<'a> {
    pub fn open(http: &'a dyn Http, vendor: &str, access: &str, secret: &str) -> Result<Self, Trouble> {
        // It becomes part of an address.
        if !vendor.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Trouble::new(Why::Vendor, ""));
        }
        if !access.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Trouble::new(Why::Key, ""));
        }
        Ok(Coupang { http, vendor: vendor.into(), access: access.into(), secret: secret.into() })
    }

    /// `query` without its `?`, already escaped: the signature covers it letter by letter.
    pub fn send(&self, method: &'static str, path: &str, query: &str, body: Option<&Value>) -> Result<Value, Trouble> {
        let url = if query.is_empty() { format!("{API}{path}") } else { format!("{API}{path}?{query}") };
        let r = patient(self.http, || {
            let date = chrono::Utc::now().format("%y%m%dT%H%M%SZ").to_string();
            let signature = sign(&self.secret, &date, method, path, query);
            let auth = format!("CEA algorithm=HmacSHA256, access-key={}, signed-date={date}, signature={signature}", self.access);
            Req::new(method, url.clone(), body.map_or(Body::None, |b| Body::Json(b.clone()))).header("Authorization", auth)
        })?;
        read(r)
    }

    pub fn ship_places(&self) -> Result<Value, Trouble> {
        self.send("GET", "/v2/providers/marketplace_openapi/apis/api/v2/vendor/shipping-place/outbound", PAGE, None)
    }

    pub fn back_places(&self) -> Result<Value, Trouble> {
        self.send("GET", &format!("/v2/providers/openapi/apis/api/v5/vendors/{}/returnShippingCenters", self.vendor), PAGE, None)
    }

    pub fn categories(&self) -> Result<Vec<(String, String)>, Trouble> {
        let v = self.send("GET", &format!("{SELLER}/meta/display-categories"), "", None)?;
        let mut out = vec![];
        leaves(&v["data"], "", &mut out);
        Ok(out)
    }

    /// Coupang's own guess from the name.
    pub fn predict(&self, name: &str) -> Result<Option<String>, Trouble> {
        let v = self.send("POST", "/v2/providers/openapi/apis/api/v1/categorization/predict", "", Some(&serde_json::json!({ "productName": name })))?;
        Ok(Some(text(&v["data"]["predictedCategoryId"])).filter(|c| !c.is_empty()))
    }

    /// What a category asks of its products.
    pub fn meta(&self, category: &str) -> Result<Value, Trouble> {
        let v = self.send("GET", &format!("{SELLER}/meta/category-related-metas/display-category-codes/{}", super::escaped(category)), "", None)?;
        Ok(v["data"].clone())
    }

    /// The new product's number.
    pub fn create(&self, body: &Value) -> Result<String, Trouble> {
        let v = self.send("POST", &format!("{SELLER}/seller-products"), "", Some(body))?;
        // Coupang's own example has the number one level deeper than its description.
        [&v["data"], &v["data"]["data"]].into_iter().map(text).find(|n| !n.is_empty()).ok_or_else(|| Trouble { maybe: true, ..Trouble::new(Why::Market, "") })
    }

    pub fn update(&self, body: &Value) -> Result<Value, Trouble> {
        self.send("PUT", &format!("{SELLER}/seller-products"), "", Some(body))
    }

    pub fn product(&self, no: &str) -> Result<Value, Trouble> {
        let v = self.send("GET", &format!("{SELLER}/seller-products/{}", super::escaped(no)), "", None)?;
        Ok(v["data"].clone())
    }

    /// Why Coupang sent a product back, in its words.
    pub fn comment(&self, no: &str) -> Result<String, Trouble> {
        let v = self.send("GET", &format!("{SELLER}/seller-products/{}/histories", super::escaped(no)), "", None)?;
        let rows = v["data"].as_array().map(Vec::as_slice).unwrap_or_default();
        Ok(rows.iter().filter(|r| text(&r["statusName"]).contains("반려") || text(&r["status"]).contains("DENIED")).map(|r| text(&r["comment"])).find(|c| !c.is_empty()).unwrap_or_default())
    }

    /// Every product that was sent with this code, deleted ones too. A code nobody sent is answered with a refusal.
    pub fn by_code(&self, code: &str) -> Result<Vec<String>, Trouble> {
        let v = match self.send("GET", &format!("{SELLER}/seller-products/external-vendor-sku-codes/{}", super::escaped(code)), "", None) {
            Err(t) if t.why == Why::Refused => return Ok(vec![]),
            answer => answer?,
        };
        Ok(v["data"].as_array().into_iter().flatten().map(|p| text(&p["sellerProductId"])).filter(|n| !n.is_empty()).collect())
    }

    /// Names of the seller's products here, up to a thousand, and whether those are all.
    pub fn names(&self) -> Result<(Vec<String>, bool), Trouble> {
        let (mut names, mut token) = (vec![], String::new());
        for _ in 0..10 {
            let query = format!("vendorId={}&nextToken={token}&maxPerPage=100", self.vendor);
            let v = self.send("GET", &format!("{SELLER}/seller-products"), &query, None)?;
            names.extend(v["data"].as_array().into_iter().flatten().filter(|p| p["statusName"] != "상품삭제").map(|p| text(&p["sellerProductName"])));
            token = super::escaped(&text(&v["nextToken"]));
            if token.is_empty() {
                return Ok((names, true));
            }
        }
        Ok((names, false))
    }

    /// `what`: `prices` or `quantities`. A price or a count changes at once, without Coupang's approval.
    pub fn set_item(&self, item: &str, what: &str, value: i64) -> Result<Value, Trouble> {
        self.send("PUT", &format!("{SELLER}/vendor-items/{}/{what}/{value}", super::escaped(item)), "", None)
    }

    /// Stops or resumes selling one item. https://developers.coupang.com/ko/api/products/resume-sales-of-each-item-of-a-product?market=KR
    pub fn sell_item(&self, item: &str, on: bool) -> Result<Value, Trouble> {
        self.send("PUT", &format!("{SELLER}/vendor-items/{}/sales/{}", super::escaped(item), if on { "resume" } else { "stop" }), "", None)
    }

    pub fn stock_of(&self, item: &str) -> Result<(bool, i64), Trouble> {
        let v = self.send("GET", &format!("{SELLER}/vendor-items/{}/inventories", super::escaped(item)), "", None)?;
        let on = v["data"]["onSale"].as_bool().ok_or_else(|| Trouble::new(Why::Market, ""))?;
        Ok((on, v["data"]["amountInStock"].as_i64().unwrap_or(0)))
    }

    pub fn ask_approval(&self, no: &str) -> Result<Value, Trouble> {
        self.send("PUT", &format!("{SELLER}/seller-products/{}/approvals", super::escaped(no)), "", None)
    }

    pub fn order_path(&self, rest: &str) -> String {
        format!("/v2/providers/openapi/apis/api/{}", rest.replace("{v}", &self.vendor))
    }
}

/// Categories without children, with the names above them.
fn leaves(v: &Value, above: &str, out: &mut Vec<(String, String)>) {
    let name = text(&v["name"]);
    let path = if above.is_empty() || name == "ROOT" { name.replace("ROOT", "") } else { format!("{above} > {name}") };
    match v["child"].as_array().filter(|c| !c.is_empty()) {
        Some(children) => children.iter().for_each(|c| leaves(c, &path, out)),
        None if v["status"] == "ACTIVE" && !path.is_empty() => out.push((text(&v["displayItemCategoryCode"]), path)),
        None => {}
    }
}
