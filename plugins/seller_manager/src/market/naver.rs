//! Naver Commerce API with an application the seller registered for their own store (`type=SELF`).
//! https://apicenter.commerce.naver.com/docs/auth
use super::{Place, Places, Seen, Trouble, Why, common, joined, patient, text};
use crate::net::{Body, Http, Req, Resp};
use base64::Engine;
use base64::alphabet::BCRYPT;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use base64::engine::DecodePaddingMode;
use serde_json::{Value, json};

const API: &str = "https://api.commerce.naver.com/external";
const SALT_CHARS: usize = 22;
/// The secret sets how long the hash takes: 15 is about two seconds, 31 is a day.
const COST_MAX: u32 = 15;

/// `<id>_<timestamp>` hashed with the application secret, which is a bcrypt salt.
pub fn sign(id: &str, secret: &str, timestamp: i64) -> Option<String> {
    let mut parts = secret.strip_prefix('$')?.split('$');
    let (_version, cost, salt) = (parts.next()?, parts.next()?.parse::<u32>().ok()?, parts.next()?);
    if parts.next().is_some() || !(4..=COST_MAX).contains(&cost) || salt.len() != SALT_CHARS {
        return None;
    }
    let config = GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::RequireNone).with_decode_allow_trailing_bits(true);
    let salt: [u8; 16] = GeneralPurpose::new(&BCRYPT, config).decode(salt).ok()?.try_into().ok()?;
    let hash = bcrypt::hash_with_salt(format!("{id}_{timestamp}"), cost, salt).ok()?;
    Some(STANDARD.encode(hash.format_for_version(bcrypt::Version::TwoA)))
}

fn trouble(r: &Resp) -> Trouble {
    let v = r.json();
    let (code, said) = (text(&v["code"]), text(&v["message"]));
    if code == "GW.IP_NOT_ALLOWED" {
        return Trouble::new(Why::Ip, &said);
    }
    let inputs: Vec<(String, String)> = v["invalidInputs"].as_array().into_iter().flatten().map(|i| (text(&i["name"]), text(&i["message"]))).filter(|(_, m)| !m.is_empty()).collect();
    let wrong: Vec<&str> = inputs.iter().map(|(_, m)| m.as_str()).collect();
    let words = if wrong.is_empty() { said } else { wrong.join(" ") };
    let about = |field: &str| if wrong.is_empty() { words.contains(field) } else { inputs.iter().any(|(name, m)| name == field || m.starts_with(field)) };
    if wrong.is_empty() {
        if let Some(t) = common(r, &words) {
            return t;
        }
        if code.is_empty() && words.is_empty() {
            return Trouble::new(Why::Market, "");
        }
    }
    let why = if about("client_secret_sign") {
        Why::Secret
    } else if about("timestamp") {
        Why::Clock
    } else if about("client_id") {
        Why::Key
    } else if !wrong.is_empty() {
        Why::Refused
    } else if r.status == 401 {
        Why::Key
    } else if r.status == 403 {
        Why::Denied
    } else if (400..500).contains(&r.status) {
        Why::Refused
    } else {
        Why::Market
    };
    Trouble::new(why, &words)
}

fn read(r: Resp) -> Result<Value, Trouble> {
    match (r.status, r.json()) {
        (200..=299, v) if !v.is_null() => Ok(v),
        // It said yes in words nobody can read.
        (200..=299, _) => Err(Trouble { maybe: true, ..Trouble::new(Why::Market, "") }),
        _ => Err(trouble(&r)),
    }
}

fn token(http: &dyn Http, id: &str, secret: &str) -> Result<String, Trouble> {
    let timestamp = chrono::Utc::now().timestamp_millis();
    let sign = sign(id, secret, timestamp).ok_or_else(|| Trouble::new(Why::Secret, ""))?;
    let form = vec![
        ("client_id", id.to_string()),
        ("timestamp", timestamp.to_string()),
        ("client_secret_sign", sign),
        ("grant_type", "client_credentials".into()),
        ("type", "SELF".into()),
    ];
    let v = read(http.send(Req::new("POST", format!("{API}/v1/oauth2/token"), Body::Form(form)))?)?;
    Some(text(&v["access_token"])).filter(|t| !t.is_empty()).ok_or_else(|| Trouble::new(Why::Market, ""))
}

fn places(v: &Value) -> Option<Places> {
    let rows = v["addressBooks"].as_array()?;
    let of = |kind: &str| {
        rows.iter()
            .filter(|r| r["addressType"] == kind)
            .map(|r| {
                let split = joined(&[&r["baseAddress"], &r["detailAddress"]]);
                Place { code: text(&r["addressBookNo"]), name: text(&r["name"]), address: if split.is_empty() { text(&r["address"]) } else { split } }
            })
            .collect()
    };
    Some(Places { ship: of("RELEASE"), back: of("REFUND_OR_EXCHANGE") })
}

pub fn look(http: &dyn Http, id: &str, secret: &str) -> Result<Seen, Trouble> {
    let naver = Naver::open(http, id, secret)?;
    let channels = naver.get("/v1/seller/channels")?;
    let name = channels.as_array().and_then(|a| a.first()).map(|c| text(&c["name"])).filter(|n| !n.is_empty());
    let places = naver.get("/v1/seller/addressbooks-for-page?page=1&size=100").ok().and_then(|v| places(&v));
    Ok(Seen { name, places })
}

/// A store with a token that lasts for hours: more than one piece of work.
pub struct Naver<'a> {
    http: &'a dyn Http,
    token: String,
}

impl<'a> Naver<'a> {
    pub fn open(http: &'a dyn Http, id: &str, secret: &str) -> Result<Self, Trouble> {
        Ok(Naver { http, token: token(http, id, secret)? })
    }

    fn send(&self, method: &'static str, path: &str, body: impl Fn() -> Body) -> Result<Resp, Trouble> {
        let auth = format!("Bearer {}", self.token);
        Ok(patient(self.http, || Req::new(method, format!("{API}{path}"), body()).header("Authorization", auth.clone()))?)
    }

    pub fn get(&self, path: &str) -> Result<Value, Trouble> {
        read(self.send("GET", path, || Body::None)?)
    }

    pub fn put(&self, path: &str, body: &Value) -> Result<Value, Trouble> {
        read(self.send("PUT", path, || Body::Json(body.clone()))?)
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value, Trouble> {
        read(self.send("POST", path, || Body::Json(body.clone()))?)
    }

    /// Returns the picture's address at Naver.
    pub fn upload(&self, name: &str, mime: &str, bytes: &[u8]) -> Result<String, Trouble> {
        const EDGE: &str = "----seller-manager-3f9c1b7e5a";
        let mut form = format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"imageFiles\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").into_bytes();
        form.extend_from_slice(bytes);
        form.extend_from_slice(format!("\r\n--{EDGE}--\r\n").as_bytes());
        let v = read(self.send("POST", "/v1/product-images/upload", || Body::Bytes(format!("multipart/form-data; boundary={EDGE}"), form.clone()))?)?;
        Some(text(&v["images"][0]["url"])).filter(|u| u.starts_with("http")).ok_or_else(|| Trouble::new(Why::Market, ""))
    }

    /// Every category a product can be put in: its number and its whole path.
    pub fn categories(&self) -> Result<Vec<(String, String)>, Trouble> {
        let v = self.get("/v1/categories?last=true")?;
        Ok(v.as_array().into_iter().flatten().map(|c| (text(&c["id"]), text(&c["wholeCategoryName"]).split('>').map(str::trim).collect::<Vec<_>>().join(" > "))).filter(|c| !c.0.is_empty()).collect())
    }

    pub fn category(&self, id: &str) -> Result<Value, Trouble> {
        self.get(&format!("/v1/categories/{}", super::escaped(id)))
    }

    /// One page of the store's products, newest first.
    pub fn products(&self, page: i64, size: i64) -> Result<Value, Trouble> {
        self.post("/v1/products/search", &json!({ "page": page, "size": size, "orderType": "NO" }))
    }

    /// The product that was sent with this code: its number and the one in its address.
    pub fn by_code(&self, code: &str) -> Result<Option<(String, String)>, Trouble> {
        let v = self.post("/v1/products/search", &json!({ "page": 1, "size": 10, "orderType": "NO", "searchKeywordType": "SELLER_CODE", "sellerManagementCode": code }))?;
        let rows = v["contents"].as_array().ok_or_else(|| Trouble::new(Why::Market, ""))?;
        let hit = rows.iter().find(|r| r["channelProducts"].as_array().is_some_and(|c| c.iter().any(|c| c["sellerManagementCode"] == code && c["statusType"] != "DELETE")));
        Ok(hit.map(|r| (text(&r["originProductNo"]), text(&r["channelProducts"][0]["channelProductNo"]))))
    }

    pub fn found(&self, no: &str) -> Result<Option<Value>, Trouble> {
        let number = no.parse::<i64>().map_or(json!(no), |n| json!(n));
        let v = self.post("/v1/products/search", &json!({ "page": 1, "size": 10, "orderType": "NO", "searchKeywordType": "PRODUCT_NO", "originProductNos": [number] }))?;
        let rows = v["contents"].as_array().ok_or_else(|| Trouble::new(Why::Market, ""))?;
        Ok(rows.iter().find(|r| text(&r["originProductNo"]) == no).map(|r| r["channelProducts"][0].clone()))
    }

    pub fn origin(&self, no: &str) -> Result<Value, Trouble> {
        self.get(&format!("/v2/products/origin-products/{}", super::escaped(no)))
    }

    /// By the number in its address, which is the one an order tells.
    pub fn at_shop(&self, no: &str) -> Result<Value, Trouble> {
        self.get(&format!("/v2/products/channel-products/{}", super::escaped(no)))
    }

    pub fn update(&self, no: &str, body: &Value) -> Result<Value, Trouble> {
        let mut body = body.clone();
        if body["originProduct"]["statusType"] == "OUTOFSTOCK" {
            body["originProduct"]["statusType"] = json!("SALE");
        }
        self.put(&format!("/v2/products/origin-products/{}", super::escaped(no)), &body)
    }

    /// `SALE` or `SUSPENSION`. https://github.com/commerce-api-naver/commerce-api/discussions/4102
    pub fn set_status(&self, no: &str, status: &str) -> Result<Value, Trouble> {
        self.put(&format!("/v1/products/origin-products/{}/change-status", super::escaped(no)), &json!({ "statusType": status }))
    }
}
