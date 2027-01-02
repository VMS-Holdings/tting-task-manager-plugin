use crate::app::App;
use crate::host::StandIn;
use crate::hosting::{self, Fail, Ftp, Login};
use crate::market::{coupang, naver};
use crate::net::{Body, Http, Req, Resp, Silent};
use crate::rpc::{lock, user};
use chrono::{Days, Local};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const NAVER_SECRET: &str = "$2a$04$abcdefghijklmnopqrstuu";

type Answer = Arc<Mutex<Box<dyn Fn(&Req) -> (u16, Value) + Send + Sync>>>;

struct Mock(Answer);

impl Http for Mock {
    fn send(&self, req: Req) -> Result<Resp, Silent> {
        let (status, body) = (lock(&self.0))(&req);
        let picture = body.as_str().and_then(|b| crate::photos::bytes_of(b).ok());
        if status == 0 { Err(Silent { maybe: true }) } else { Ok(Resp { status, kind: "application/json".into(), body: picture.unwrap_or_else(|| body.to_string().into_bytes()) }) }
    }
}

struct Bench {
    app: Arc<App>,
    answer: Answer,
    secrets: Arc<Mutex<HashMap<String, String>>>,
    notices: Arc<Mutex<Vec<Value>>>,
    hosting: Hosting,
}

/// What went up to the seller's hosting, and what it says to the next one.
#[derive(Clone, Default)]
struct Hosting(Arc<Mutex<(Vec<String>, Option<Fail>)>>);

impl Hosting {
    fn names(&self) -> Vec<String> {
        lock(&self.0).0.clone()
    }
}

impl Ftp for Hosting {
    fn put(&self, to: &Login, files: &[(String, Vec<u8>)]) -> Result<(), Fail> {
        assert_eq!((to.host.user.as_str(), to.pass.as_str()), ("shop", " p w "));
        let mut h = lock(&self.0);
        h.1.take().map_or(Ok(()), Err)?;
        h.0.extend(files.iter().map(|f| f.0.clone()));
        Ok(())
    }

    fn remove(&self, _: &Login, name: &str) -> Result<(), Fail> {
        lock(&self.0).0.retain(|n| n != name);
        Ok(())
    }
}

fn host_args() -> Value {
    json!({ "name": "", "ftp": "ftp.shop.example", "user": "shop", "pass": " p w ", "dir": "/goods", "web": "https://img.shop.example/goods/" })
}

impl Bench {
    fn new() -> Bench {
        static N: AtomicU64 = AtomicU64::new(0);
        let answer: Answer = Arc::new(Mutex::new(Box::new(works)));
        let hosting = Hosting::default();
        let db = std::env::temp_dir().join(format!("seller-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))).join("t.sqlite");
        let _ = std::fs::remove_file(&db);
        let app = App::at(Box::new(Mock(answer.clone())), Box::new(hosting.clone()), db);
        let secrets: Arc<Mutex<HashMap<String, String>>> = Arc::default();
        let notices: Arc<Mutex<Vec<Value>>> = Arc::default();
        let (kept, told) = (secrets.clone(), notices.clone());
        let host: StandIn = Arc::new(move |method, p| {
            let key = p["key"].as_str().unwrap_or_default().to_string();
            match method {
                "host.secret" => Ok(json!({ "value": lock(&kept).get(&key) })),
                "host.set_secret" => {
                    match p["value"].as_str() {
                        Some(v) => lock(&kept).insert(key, v.into()),
                        None => lock(&kept).remove(&key),
                    };
                    Ok(json!({}))
                }
                _ => {
                    lock(&told).push(p.clone());
                    Ok(Value::Null)
                }
            }
        });
        *lock(&app.host.stand_in) = Some(host);
        Bench { app, answer, secrets, notices, hosting }
    }

    fn answers(&self, f: impl Fn(&Req) -> (u16, Value) + Send + Sync + 'static) {
        *lock(&self.answer) = Box::new(f);
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.app.call(name, &args).unwrap()
    }

    fn store(&self) -> Value {
        self.call("state", json!({}))["stores"][0].clone()
    }

    fn sql(&self, sql: &str) {
        self.app.db().unwrap().execute(sql, []).unwrap();
    }
}

fn works(req: &Req) -> (u16, Value) {
    let v = if req.url.ends_with("/oauth2/token") {
        json!({ "access_token": "t", "expires_in": 10800, "token_type": "Bearer" })
    } else if req.url.ends_with("/seller/channels") {
        json!([{ "channelNo": 1, "name": "포근한집" }])
    } else if req.url.contains("/addressbooks-for-page") {
        json!({ "addressBooks": [
            { "addressBookNo": 7, "name": "창고", "addressType": "RELEASE", "baseAddress": "경기 광주시", "detailAddress": "1동" },
            { "addressBookNo": 8, "name": "반품", "addressType": "REFUND_OR_EXCHANGE", "address": "경기 이천시" }
        ] })
    } else if req.url.contains("/shipping-place/outbound") {
        json!({ "content": [
            { "outboundShippingPlaceCode": 74010, "shippingPlaceName": "창고", "usable": true, "placeAddresses": [{ "returnAddress": "경기 광주시", "returnAddressDetail": "1동" }] },
            { "outboundShippingPlaceCode": 1, "shippingPlaceName": "옛 창고", "usable": false }
        ] })
    } else {
        json!({ "code": 200, "data": { "content": [{ "returnCenterCode": "1000274592", "shippingPlaceName": "반품", "usable": true, "placeAddresses": [] }] } })
    };
    (200, v)
}

fn naver_args() -> Value {
    json!({ "market": "naver", "name": "", "keys": { "id": " client123 ", "secret": NAVER_SECRET } })
}

fn coupang_args() -> Value {
    json!({ "market": "coupang", "name": "쿠팡점", "keys": { "vendor": "a00012345", "access": "ak", "secret": "sk" } })
}

fn issued(days_ago: u64) -> Value {
    let mut args = coupang_args();
    args["issued"] = json!((Local::now().date_naive() - Days::new(days_ago)).to_string());
    args
}

fn unknown_key() -> (u16, Value) {
    (401, json!({ "code": "ERROR", "message": "Specified key is not registered." }))
}

/// Expected values come from Python's bcrypt and hmac.
#[test]
fn signs_as_the_marketplaces_do() {
    assert_eq!(naver::sign("client123", NAVER_SECRET, 1700000000000).unwrap(), "JDJhJDA0JGFiY2RlZmdoaWprbG1ub3BxcnN0dXU3M3V4ZU5pYnJHRmx0ODdiREFBUVBLM256bHZzRUNH");
    for bad in ["", "secret", "$2a$04$short", "$2a$31$abcdefghijklmnopqrstuu", "$2a$04$abcdefghijklmnopqrstu!", "$2a$04$abcdefghijklmnopqrstuu$x"] {
        assert_eq!(naver::sign("client123", bad, 1), None, "{bad}");
    }
    assert_eq!(coupang::sign("secret", "241229T010203Z", "GET", "/v2/path", "pageSize=50&pageNum=1"), "14ce487a123ed2b2d535d2009f4b4c5ed892f13854a97120c99ee8661f0259c2");
}

#[test]
fn connects_both_marketplaces() {
    let b = Bench::new();
    assert_eq!(b.call("stores.connect", naver_args())["ok"], true);
    assert_eq!(b.call("stores.connect", coupang_args())["ok"], true);
    let state = b.call("state", json!({}));
    let (n, c) = (&state["stores"][0], &state["stores"][1]);
    assert_eq!((&n["name"], &n["account"], &n["state"], &n["key_ends"]), (&json!("포근한집"), &json!("client123"), &json!("ok"), &Value::Null));
    assert_eq!(n["places"], json!({ "ship": [{ "code": "7", "name": "창고", "address": "경기 광주시 1동" }], "back": [{ "code": "8", "name": "반품", "address": "경기 이천시" }] }));
    assert_eq!((&c["name"], &c["account"], &c["days_left"], &c["ending"]), (&json!("쿠팡점"), &json!("A00012345"), &json!(180), &json!(false)));
    assert_eq!(c["places"]["ship"], json!([{ "code": "74010", "name": "창고", "address": "경기 광주시 1동" }]));
    assert_eq!(lock(&b.secrets).len(), 2);
    assert!(!state.to_string().contains(NAVER_SECRET));
}

#[test]
fn the_requests_carry_the_signature() {
    let b = Bench::new();
    b.answers(|r| {
        if r.url.ends_with("/oauth2/token") {
            let Body::Form(form) = &r.body else { panic!() };
            let form: HashMap<_, _> = form.iter().cloned().collect();
            assert_eq!((r.method, form["type"].as_str(), form["grant_type"].as_str(), form["client_id"].as_str()), ("POST", "SELF", "client_credentials", "client123"));
            assert_eq!(form["client_secret_sign"], naver::sign("client123", NAVER_SECRET, form["timestamp"].parse().unwrap()).unwrap());
        } else if r.url.contains("commerce.naver.com") {
            assert_eq!(r.headers, [("Authorization", "Bearer t".to_string())]);
        } else {
            let auth = &r.headers[0].1;
            let part = |k: &str| auth.split(k).nth(1).unwrap().split(',').next().unwrap().to_string();
            let (path, query) = r.url.strip_prefix("https://api-gateway.coupang.com").unwrap().split_once('?').unwrap();
            assert!(auth.starts_with("CEA algorithm=HmacSHA256, access-key=ak, signed-date="), "{auth}");
            assert_eq!(part("signature="), coupang::sign("sk", &part("signed-date="), "GET", path, query));
        }
        works(r)
    });
    assert_eq!(b.call("stores.connect", naver_args())["ok"], true);
    assert_eq!(b.call("stores.connect", coupang_args())["ok"], true);
}

fn named_input(field: &str) -> Value {
    json!({ "code": "BadRequest", "message": "x", "invalidInputs": [{ "name": field, "message": format!("{field} 항목이 유효하지 않습니다.") }] })
}

#[test]
fn says_why_and_keeps_nothing() {
    let cases = [
        (naver_args(), 403, json!({ "code": "GW.IP_NOT_ALLOWED", "message": "x" }), "ip"),
        (naver_args(), 400, json!({ "code": "BadRequest", "message": "client_id 항목이 유효하지 않습니다." }), "key"),
        (naver_args(), 400, json!({ "code": "BadRequest", "message": "client_secret_sign 항목이 유효하지 않습니다." }), "secret"),
        (naver_args(), 400, json!({ "code": "BadRequest", "message": "timestamp 항목이 유효하지 않습니다." }), "clock"),
        (naver_args(), 400, named_input("client_secret_sign"), "secret"),
        (naver_args(), 400, named_input("client_id"), "key"),
        (naver_args(), 400, named_input("timestamp"), "clock"),
        (naver_args(), 400, named_input("type"), "refused"),
        (naver_args(), 400, json!({ "code": "BadRequest", "invalidInputs": [{ "name": "client_secret_sign", "message": "x" }] }), "secret"),
        (naver_args(), 400, json!({ "code": "BadRequest", "invalidInputs": [{ "name": "sellerTags", "message": "등록할 수 없는 태그입니다: timestamp" }] }), "refused"),
        (naver_args(), 429, json!({ "code": "GW.RATE_LIMIT" }), "rate"),
        (naver_args(), 0, Value::Null, "offline"),
        (naver_args(), 200, Value::Null, "market"),
        (issued(3), 401, unknown_key().1, "key"),
        (coupang_args(), 401, json!({ "code": "ERROR", "message": "Invalid signature." }), "secret"),
        (coupang_args(), 403, json!({ "code": "ERROR", "message": "Your ip address 1.2.3.4 is not allowed for this request." }), "ip"),
        (coupang_args(), 200, json!({ "code": "ERROR", "message": "vendorId is not yours" }), "vendor"),
        (coupang_args(), 503, json!({}), "market"),
    ];
    for (args, status, body, code) in cases {
        let b = Bench::new();
        let shown = body.clone();
        b.answers(move |_| (status, body.clone()));
        let r = b.call("stores.connect", args);
        assert_eq!((&r["ok"], &r["trouble"]["code"]), (&json!(false), &json!(code)), "{status} {shown}");
        assert_eq!(b.store(), Value::Null);
        assert!(lock(&b.secrets).is_empty());
    }
}

#[test]
fn a_new_coupang_key_waits_until_coupang_turns_it_on() {
    let b = Bench::new();
    let told = || lock(&b.notices).drain(..).map(|n| n["key"].clone()).collect::<Vec<_>>();
    let round = |ago: i64| {
        b.sql(&format!("UPDATE stores SET checked_at = checked_at - {ago}"));
        crate::stores::refresh(&b.app, true).unwrap()["checked"].clone()
    };
    b.call("stores.step", json!({ "market": "coupang", "step": 4 }));
    b.answers(|_| unknown_key());
    assert_eq!(b.call("stores.connect", issued(0)), json!({ "ok": true, "id": 1, "wait": true }));
    assert_eq!((&b.store()["state"], lock(&b.secrets).len()), (&json!("wait"), 1));
    assert_eq!(b.call("state", json!({}))["steps"]["coupang"], 0);
    assert_eq!(b.call("stores.check", json!({ "id": 1 })), json!({ "ok": false, "wait": true }));
    assert_eq!((round(0), round(15 * 60)), (json!(0), json!(1)));
    b.answers(|_| (0, Value::Null));
    assert_eq!((round(15 * 60), round(0), b.store()["state"].clone()), (json!(1), json!(0), json!("wait")));

    b.call("features.set", json!({ "id": "sell", "on": true }));
    b.call("sell.collect", json!({}));
    assert_eq!(b.call("sell.orders", json!({}))["trouble"], Value::Null, "waiting is not a trouble");
    assert!(told().is_empty());

    b.answers(|_| unknown_key());
    let again = b.call("stores.rekey", json!({ "id": 1, "name": "쿠팡점", "keys": { "vendor": "A2", "access": "ak2", "secret": "sk2" } }));
    assert_eq!((&again["wait"], &b.store()["account"]), (&json!(true), &json!("A2")));
    b.answers(works);
    round(15 * 60);
    assert_eq!((told(), &b.store()["state"]), (vec![json!("notice.joined")], &json!("ok")));
    b.answers(|_| unknown_key());
    b.call("stores.check", json!({ "id": 1 }));
    assert_eq!(b.store()["state"], "key", "a key that worked is not new");
}

#[test]
fn a_key_that_never_turns_on_is_a_wrong_one() {
    let b = Bench::new();
    b.answers(|_| unknown_key());
    b.call("stores.connect", coupang_args());
    b.sql("UPDATE stores SET checked_at = 0, waits_since = waits_since - 2 * 24 * 60 * 60");
    crate::stores::refresh(&b.app, true).unwrap();
    assert_eq!((&b.store()["state"], &lock(&b.notices)[0]["key"]), (&json!("key"), &json!("notice.unjoined")));
    assert_eq!(b.call("stores.rekey", json!({ "id": 1, "keys": coupang_args()["keys"] }))["trouble"]["code"], "key");
}

#[test]
fn new_coupang_keys_do_not_end_a_connection_that_works() {
    let b = Bench::new();
    b.call("stores.connect", coupang_args());
    let of_old = |r: &Req| r.headers.iter().any(|(_, v)| v.contains("access-key=ak,"));
    let renew = || b.call("stores.rekey", json!({ "id": 1, "name": "쿠팡점", "keys": { "vendor": "A00012345", "access": "ak2", "secret": "sk2" } }));
    b.answers(move |r| if of_old(r) { works(r) } else { unknown_key() });
    assert_eq!(renew()["trouble"]["code"], "new");
    assert_eq!((&b.store()["state"], lock(&b.secrets)["store.1.keys"].contains("ak2")), (&json!("ok"), false));
    b.answers(|_| unknown_key());
    assert_eq!(renew(), json!({ "ok": true, "id": 1, "wait": true }));
    assert_eq!((&b.store()["state"], lock(&b.secrets)["store.1.keys"].contains("ak2")), (&json!("wait"), true));
}

#[test]
fn a_store_that_sold_before_says_why_no_orders_come_while_it_waits() {
    let b = Bench::new();
    b.call("features.set", json!({ "id": "sell", "on": true }));
    b.call("stores.connect", coupang_args());
    b.call("sell.collect", json!({}));
    b.answers(|_| (403, json!({ "message": "Your ip address is not allowed" })));
    b.call("stores.check", json!({ "id": 1 }));
    assert_eq!(b.store()["state"], "ip");
    b.answers(|r| if r.headers.iter().any(|(_, v)| v.contains("access-key=ak,")) { (403, json!({ "message": "Your ip address is not allowed" })) } else { unknown_key() });
    let mut again = coupang_args();
    again["keys"]["access"] = json!("ak2");
    assert_eq!(b.call("stores.connect", again), json!({ "ok": true, "id": 1, "wait": true }));
    b.call("sell.collect", json!({}));
    assert_eq!(b.call("sell.orders", json!({}))["trouble"], json!({ "store": 1, "trouble": { "code": "wait", "words": "" } }));
}

#[test]
fn connecting_a_waiting_store_again_goes_on_with_it() {
    let b = Bench::new();
    b.answers(|_| unknown_key());
    b.call("stores.connect", coupang_args());
    b.call("stores.rename", json!({ "id": 1, "name": "본점" }));
    b.call("stores.step", json!({ "market": "coupang", "step": 4 }));
    b.answers(works);
    assert_eq!(b.call("stores.connect", coupang_args()), json!({ "ok": true, "id": 1, "wait": false }));
    let state = b.call("state", json!({}));
    assert_eq!((state["stores"].as_array().unwrap().len(), &state["stores"][0]["name"], &state["steps"]["coupang"]), (1, &json!("본점"), &json!(0)));
}

#[test]
fn a_store_takes_another_name() {
    let b = Bench::new();
    b.call("stores.connect", coupang_args());
    let mut other = coupang_args();
    other["keys"]["vendor"] = json!("A2");
    b.call("stores.connect", other);
    let name = |to: &str| b.call("stores.rename", json!({ "id": 2, "name": to }))["name"].clone();
    assert_eq!([name("둘째"), name(" "), name("쿠팡점")], ["둘째", "둘째", "쿠팡점 2"]);
}

#[test]
fn counts_the_orders_of_the_last_days_and_keeps_none() {
    let b = Bench::new();
    b.call("stores.connect", naver_args());
    b.call("stores.connect", coupang_args());
    let day = |ago| (chrono::Utc::now() - chrono::Duration::days(ago)).to_rfc3339();
    let line = move |id: &str, order: &str, ago, status: &str| json!({ "order": { "orderId": order, "paymentDate": day(ago) }, "productOrder": { "productOrderId": id, "productOrderStatus": status } });
    b.answers(move |r| {
        if r.url.contains("last-changed-statuses") {
            (200, json!({ "data": { "lastChangeStatuses": [{ "productOrderId": "a" }] } }))
        } else if r.url.ends_with("product-orders/query") {
            (200, json!({ "data": [line("a", "1", 1, "PAYED"), line("b", "1", 1, "PAYED"), line("c", "2", 2, "DELIVERING"), line("d", "3", 2, "CANCELED"), line("e", "4", 30, "DELIVERED")] }))
        } else if r.url.contains("/ordersheets") {
            (403, json!({ "code": "ERROR", "message": "Access denied" }))
        } else {
            works(r)
        }
    });
    let recent = |id| b.call("stores.recent", json!({ "id": id }));
    assert_eq!((&recent(1)["orders"], &recent(2)["trouble"]["code"]), (&json!(2), &json!("denied")));
    let kept: i64 = b.app.db().unwrap().query_row("SELECT count(*) FROM orders", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 0);
}

#[test]
fn refuses_what_cannot_be_right() {
    let b = Bench::new();
    let fails = |name: &str, args: Value| b.app.call(name, &args).unwrap_err();
    assert_eq!(fails("stores.connect", json!({ "market": "naver", "keys": { "id": "x" } })), user("error.need_keys"));
    let mut args = coupang_args();
    args["issued"] = json!((Local::now().date_naive() + Days::new(2)).to_string());
    assert_eq!(fails("stores.connect", args.clone()), user("error.issued"));
    args["issued"] = json!((Local::now().date_naive() - Days::new(180)).to_string());
    assert_eq!(fails("stores.connect", args.clone()), user("error.issued"));
    args["issued"] = Value::Null;
    args["keys"]["vendor"] = json!("A1/../x");
    assert_eq!(b.call("stores.connect", args)["trouble"]["code"], "vendor");
    b.call("stores.connect", naver_args());
    assert_eq!(fails("stores.connect", naver_args()), user("error.already"));
    assert_eq!(fails("stores.check", json!({ "id": 99 })), user("error.gone"));
}

#[test]
fn a_store_without_its_keychain_is_not_kept() {
    let b = Bench::new();
    *lock(&b.app.host.stand_in) = Some(Arc::new(|_, _| Err("no".into())));
    assert_eq!(b.app.call("stores.connect", &naver_args()).unwrap_err(), user("error.keychain"));
    assert_eq!(b.store(), Value::Null);
}

#[test]
fn breaks_mends_and_takes_new_keys() {
    let b = Bench::new();
    b.call("stores.connect", naver_args());
    let id = b.store()["id"].clone();
    b.answers(|_| (0, Value::Null));
    assert_eq!(b.call("stores.check", json!({ "id": id }))["trouble"]["code"], "offline");
    assert_eq!(b.store()["state"], "ok");
    assert_eq!(crate::stores::refresh(&b.app, true).unwrap()["checked"], 0);
    b.answers(|_| (403, json!({ "code": "GW.IP_NOT_ALLOWED", "message": "호출이 허용되지 않은 IP입니다." })));
    b.call("stores.check", json!({ "id": id }));
    assert_eq!((&b.store()["state"], &b.store()["words"]), (&json!("ip"), &json!("호출이 허용되지 않은 IP입니다.")));
    b.answers(works);
    b.call("stores.check", json!({ "id": id }));
    assert_eq!(b.store()["state"], "ok");
    let r = b.call("stores.rekey", json!({ "id": id, "name": "새 이름", "keys": { "id": "other", "secret": NAVER_SECRET } }));
    assert_eq!(r["ok"], true);
    assert_eq!((&b.store()["name"], &b.store()["account"]), (&json!("새 이름"), &json!("other")));
    assert!(lock(&b.secrets)[&format!("store.{id}.keys")].contains("other"));
    lock(&b.secrets).clear();
    b.call("stores.check", json!({ "id": id }));
    assert_eq!(b.store()["state"], "key");
}

#[test]
fn an_answer_about_replaced_keys_is_dropped() {
    let b = Bench::new();
    b.call("stores.connect", naver_args());
    let id = b.store()["id"].clone();
    let app = b.app.clone();
    b.answers(move |_| {
        app.db().unwrap().execute("UPDATE stores SET turn = turn + 1", []).unwrap();
        (403, json!({ "code": "GW.IP_NOT_ALLOWED" }))
    });
    b.call("stores.check", json!({ "id": id }));
    assert_eq!(b.store()["state"], "ok");
}

#[test]
fn tells_once_when_it_breaks_or_a_key_is_about_to_end() {
    let b = Bench::new();
    b.call("stores.connect", coupang_args());
    let round = || crate::stores::refresh(&b.app, true).unwrap();
    assert_eq!(round()["checked"], 0);
    assert!(lock(&b.notices).is_empty());
    b.answers(|_| (403, json!({ "message": "Your ip address is not allowed" })));
    for _ in 0..2 {
        b.sql("UPDATE stores SET checked_at = 0");
        assert_eq!(round()["checked"], 1);
    }
    assert_eq!(lock(&b.notices).iter().map(|n| n["key"].clone()).collect::<Vec<_>>(), ["notice.broken"]);
    lock(&b.notices).clear();
    for left in [14, 10, 3, 1, 0] {
        b.sql(&format!("UPDATE stores SET key_ends = '{}'", Local::now().date_naive() + Days::new(left)));
        round();
    }
    assert_eq!(lock(&b.notices).iter().map(|n| n["vars"]["n"].clone()).collect::<Vec<_>>(), [14, 3]);
    assert_eq!(b.store()["ending"], true);
}

/// The background check is asking when the seller puts in a new key or disconnects.
#[test]
fn a_late_answer_tells_nothing() {
    let told = |b: &Bench| lock(&b.notices).drain(..).map(|n| n["key"].clone()).collect::<Vec<_>>();
    let due = |days| (Local::now().date_naive() + Days::new(days)).to_string();
    let b = Bench::new();
    b.call("stores.connect", coupang_args());
    b.sql(&format!("UPDATE stores SET checked_at = 0, key_ends = '{}'", due(3)));
    let (app, fresh) = (b.app.clone(), due(179));
    b.answers(move |_| {
        app.db().unwrap().execute("UPDATE stores SET key_ends = ?1, told = NULL, turn = turn + 1", [&fresh]).unwrap();
        (401, json!({ "code": "ERROR", "message": "Specified key is not registered." }))
    });
    crate::stores::refresh(&b.app, true).unwrap();
    assert_eq!((told(&b), &b.store()["state"]), (vec![], &json!("ok")));
    b.answers(works);
    b.sql(&format!("UPDATE stores SET key_ends = '{}'", due(14)));
    crate::stores::refresh(&b.app, true).unwrap();
    assert_eq!(told(&b), ["notice.ending"]);

    let b = Bench::new();
    b.call("stores.connect", naver_args());
    b.call("stores.connect", coupang_args());
    b.sql("UPDATE stores SET checked_at = 0");
    let app = b.app.clone();
    b.answers(move |r| {
        if r.url.ends_with("/oauth2/token") {
            app.call("stores.remove", &json!({ "id": 2 })).unwrap();
        }
        works(r)
    });
    assert_eq!(crate::stores::refresh(&b.app, true).unwrap()["checked"], 1);
    assert_eq!(told(&b), Vec::<Value>::new());
}

#[test]
fn a_page_in_front_of_the_marketplace_breaks_nothing() {
    for args in [naver_args(), coupang_args()] {
        let b = Bench::new();
        b.call("stores.connect", args);
        b.answers(|_| (403, json!("<html>Access Denied</html>")));
        assert_eq!(b.call("stores.check", json!({ "id": 1 }))["trouble"]["code"], "market");
        assert_eq!(b.store()["state"], "ok");
    }
}

#[test]
fn a_key_long_past_its_end_is_told_as_such() {
    let b = Bench::new();
    b.call("stores.connect", coupang_args());
    b.sql(&format!("UPDATE stores SET key_ends = '{}'", Local::now().date_naive() - Days::new(20)));
    crate::stores::refresh(&b.app, true).unwrap();
    assert_eq!(lock(&b.notices)[0]["key"], "notice.ended");
}

#[test]
fn new_keys_keep_places_that_could_not_be_read() {
    let b = Bench::new();
    b.call("stores.connect", naver_args());
    let before = b.store()["places"].clone();
    b.answers(|r| if r.url.contains("addressbooks") { (500, json!({})) } else { works(r) });
    let mut args = naver_args();
    args["id"] = json!(1);
    b.call("stores.rekey", args);
    assert_eq!(b.store()["places"], before);
}

#[test]
fn a_key_with_letters_no_key_has_is_a_bad_key() {
    let b = Bench::new();
    let mut args = coupang_args();
    args["keys"]["access"] = json!("키abc");
    assert_eq!(b.call("stores.connect", args)["trouble"]["code"], "key");
}

#[test]
fn disconnecting_forgets_the_keys_but_not_which_store_it_was() {
    let b = Bench::new();
    b.call("stores.connect", naver_args());
    let id = b.store()["id"].as_i64().unwrap();
    b.call("stores.remove", json!({ "id": id }));
    assert!(lock(&b.secrets).is_empty());
    b.call("stores.connect", naver_args());
    assert_eq!(b.store()["id"], id);
}

#[test]
fn reads_this_computers_address() {
    struct Plain(&'static str);
    impl Http for Plain {
        fn send(&self, _: Req) -> Result<Resp, Silent> {
            Ok(Resp { status: 200, kind: String::new(), body: self.0.into() })
        }
    }
    assert_eq!(crate::net::my_ip(&Plain("203.0.113.24\n")).as_deref(), Some("203.0.113.24"));
    assert_eq!(crate::net::my_ip(&Plain("<html>")), None);
}

mod work {
    use super::*;
    use crate::reg::sale::follow;
    use crate::sell::collect;

    const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

    /// Both marketplaces, remembering what was sent to them.
    #[derive(Default)]
    struct Market {
        hosting: Hosting,
        /// The hosting has a picture for photos that are not there.
        shows_missing: bool,
        /// `METHOD path` and body of everything that changes something.
        sent: Vec<(String, Value)>,
        naver_product: Option<Value>,
        coupang_product: Option<Value>,
        status: &'static str,
        /// Coupang's items whose selling was stopped, and what is left of each.
        stopped: Vec<String>,
        left: i64,
        /// Naver answers yes to a new status without taking it.
        deaf: bool,
        /// Coupang approved it once, whatever it says now.
        approved: bool,
        /// Another product with the same code was made and deleted before.
        deleted: bool,
        pictures: usize,
        orders: Vec<Value>,
        sheets: Vec<Value>,
        /// One Naver category, and the certificates Coupang knows in its own.
        category: Value,
        certs: Value,
        /// How Naver describes the options of whatever was ordered.
        asks: Value,
        asked: i64,
        /// Answers for the next calls whose address has this in it.
        next: Vec<(&'static str, u16, Value)>,
    }

    impl Market {
        fn answer(&mut self, r: &Req) -> (u16, Value) {
            let body = if let Body::Json(v) = &r.body { v.clone() } else { Value::Null };
            let path = r.url.split("//").nth(1).unwrap().split_once('/').unwrap().1.split('?').next().unwrap().to_string();
            if let Some(i) = self.next.iter().position(|n| r.url.contains(n.0)) {
                let (_, status, v) = self.next.remove(i);
                if status == 0 {
                    self.keep(r.method, &path, &body);
                }
                return (status, v);
            }
            if r.method != "GET" && !path.ends_with("token") && !path.ends_with("search") && !path.ends_with("query") {
                self.sent.push((format!("{} {path}", r.method), body.clone()));
            }
            self.keep(r.method, &path, &body);
            let v = match path.as_str() {
                p if p.starts_with("goods/") => if self.shows_missing || self.hosting.names().iter().any(|n| p.ends_with(n) && !p.contains("no-")) { json!(PIXEL) } else { Value::Null },
                p if p.ends_with("product-images/upload") => {
                    self.pictures += 1;
                    json!({ "images": [{ "url": format!("https://shop-phinf.pstatic.net/{}.png", self.pictures) }] })
                },
                "external/v2/products" => json!({ "originProductNo": 11, "smartstoreChannelProductNo": 22 }),
                "external/v1/categories/500" => self.category.clone(),
                "external/v2/products/origin-products/11" => match &self.naver_product {
                    Some(p) => p.clone(),
                    None => return (404, json!({ "code": "NOT_FOUND", "message": "상품이 없습니다" })),
                },
                p if p.contains("/channel-products/") => {
                    self.asked += 1;
                    match &self.asks {
                        Value::Null => return (404, json!({ "code": "NOT_FOUND", "message": "상품이 없습니다" })),
                        info => json!({ "originProduct": { "detailAttribute": { "optionInfo": info } } }),
                    }
                }
                "external/v1/products/origin-products/11/change-status" => {
                    if !self.deaf {
                        self.naver_product.as_mut().unwrap()["originProduct"]["statusType"] = body["statusType"].clone();
                    }
                    json!({ "originProductNo": 11 })
                }
                "external/v1/products/search" => {
                    let there = self.naver_product.as_ref().map(|p| json!({ "originProductNo": 11, "channelProducts": [{ "channelProductNo": 22, "statusType": p["originProduct"]["statusType"], "name": p["originProduct"]["name"], "sellerManagementCode": p["originProduct"]["detailAttribute"]["sellerCodeInfo"]["sellerManagementCode"] }] }));
                    json!({ "contents": there.into_iter().collect::<Vec<_>>(), "totalElements": 1 })
                }
                p if p.ends_with("last-changed-statuses") => json!({ "data": { "lastChangeStatuses": self.orders.iter().map(|o| json!({ "productOrderId": o["productOrder"]["productOrderId"] })).collect::<Vec<_>>() } }),
                p if p.ends_with("product-orders/query") => json!({ "data": self.orders }),
                p if p.ends_with("product-orders/confirm") => json!({ "data": { "successProductOrderInfos": body["productOrderIds"].as_array().unwrap().iter().map(|i| json!({ "productOrderId": i })).collect::<Vec<_>>() } }),
                p if p.ends_with("product-orders/dispatch") => json!({ "data": { "successProductOrderIds": ["N1"], "failProductOrderInfos": [{ "productOrderId": "N2", "message": "이미 취소된 주문이에요" }] } }),
                p if p.contains("category-related-metas") => json!({ "code": "SUCCESS", "data": {
                    "attributes": [
                        { "attributeTypeName": "색상", "required": "MANDATORY", "exposed": "EXPOSED", "inputType": "INPUT", "groupNumber": "NONE" },
                        { "attributeTypeName": "수량", "required": "MANDATORY", "exposed": "EXPOSED", "groupNumber": "NONE" },
                        { "attributeTypeName": "사이즈", "required": "OPTIONAL", "exposed": "EXPOSED", "groupNumber": "NONE" },
                        { "attributeTypeName": "무게", "required": "OPTIONAL", "exposed": "NONE", "groupNumber": "NONE" }
                    ],
                    "noticeCategories": [{ "noticeCategoryName": "기타 재화", "noticeCategoryDetailNames": [{ "noticeCategoryDetailName": "품명 및 모델명", "required": "MANDATORY" }, { "noticeCategoryDetailName": "A/S 책임자와 전화번호", "required": "MANDATORY" }, { "noticeCategoryDetailName": "인증 사항", "required": "MANDATORY" }] }],
                    "certifications": self.certs
                } }),
                p if p.contains("external-vendor-sku-codes") => match &self.coupang_product {
                    _ if self.deleted => json!({ "code": "SUCCESS", "data": [{ "sellerProductId": 32 }, { "sellerProductId": 33 }] }),
                    Some(_) => json!({ "code": "SUCCESS", "data": [{ "sellerProductId": 33 }] }),
                    None => return (400, json!({ "code": "ERROR", "message": "not found" })),
                },
                p if p.ends_with("seller-products/33/histories") => json!({ "code": "SUCCESS", "data": [{ "status": "승인반려", "statusName": "승인반려", "comment": "대표 사진에 글자가 있어요" }] }),
                p if p.ends_with("seller-products/32") => json!({ "code": "SUCCESS", "data": { "sellerProductId": 32, "statusName": "상품삭제" } }),
                p if p.ends_with("seller-products/33") => {
                    let mut v = self.coupang_product.clone().unwrap();
                    v["sellerProductId"] = json!(33);
                    v["statusName"] = json!(self.status);
                    v["productId"] = json!(44);
                    for (n, i) in v["items"].as_array_mut().unwrap().iter_mut().enumerate() {
                        i["sellerProductItemId"] = json!(500 + n);
                        i["vendorItemId"] = if self.approved || self.status == "승인완료" { json!(700 + n) } else { Value::Null };
                    }
                    json!({ "code": "SUCCESS", "data": v })
                }
                p if p.ends_with("/seller-products") => json!({ "code": "SUCCESS", "data": 33 }),
                p if p.ends_with("/approvals") => {
                    self.status = "승인대기중";
                    json!({ "code": "SUCCESS", "data": 33 })
                }
                p if p.contains("/vendor-items/") => {
                    let mut rest = p.split("/vendor-items/").nth(1).unwrap().splitn(2, '/');
                    let (item, what) = (rest.next().unwrap().to_string(), rest.next().unwrap());
                    match what {
                        "inventories" => return (200, json!({ "code": "SUCCESS", "data": { "onSale": !self.stopped.contains(&item), "amountInStock": self.left } })),
                        "sales/stop" => self.stopped.push(item),
                        "sales/resume" => self.stopped.retain(|i| *i != item),
                        _ => {}
                    }
                    json!({ "code": "SUCCESS" })
                }
                p if p.ends_with("/ordersheets") => {
                    let want = r.url.split("status=").nth(1).unwrap().split('&').next().unwrap();
                    json!({ "code": 200, "data": self.sheets.iter().filter(|s| s["status"] == want).collect::<Vec<_>>(), "nextToken": "" })
                }
                p if p.ends_with("/acknowledgement") => json!({ "code": 200, "data": { "responseList": body["shipmentBoxIds"].as_array().unwrap().iter().map(|b| json!({ "shipmentBoxId": b, "succeed": true })).collect::<Vec<_>>() } }),
                p if p.ends_with("/orders/invoices") => json!({ "code": 200, "data": { "responseList": body["orderSheetInvoiceApplyDtos"].as_array().unwrap().iter().map(|b| json!({ "shipmentBoxId": b["shipmentBoxId"], "succeed": true })).collect::<Vec<_>>() } }),
                _ => return works(r),
            };
            (200, v)
        }

        fn keep(&mut self, method: &str, path: &str, body: &Value) {
            if path == "external/v2/products" || (method == "PUT" && path.contains("origin-products") && !path.ends_with("change-status")) {
                self.naver_product = Some(body.clone());
            }
            if path.ends_with("/seller-products") && method != "GET" {
                self.coupang_product = Some(body.clone());
            }
        }

        fn count(&self, what: &str) -> usize {
            self.sent.iter().filter(|s| s.0 == what).count()
        }

        fn body(&self, end: &str) -> Value {
            self.sent.iter().rev().find(|s| s.0.ends_with(end)).unwrap().1.clone()
        }
    }

    fn bench() -> (Bench, Arc<Mutex<Market>>) {
        let b = Bench::new();
        b.call("stores.connect", naver_args());
        b.call("stores.connect", coupang_args());
        let market = Arc::new(Mutex::new(Market { category: json!({ "id": "500" }), left: 5, hosting: b.hosting.clone(), ..Default::default() }));
        let m = market.clone();
        b.answers(move |r| lock(&m).answer(r));
        for id in ["register", "page", "sell"] {
            b.call("features.set", json!({ "id": id, "on": true }));
        }
        b.call("photos.host", host_args());
        (b, market)
    }

    fn product(b: &Bench) -> i64 {
        let photo = b.call("photos.add", json!({ "data": PIXEL, "w": 1, "h": 1, "thumb": PIXEL }))["id"].clone();
        b.call("seller.save", json!({ "seller": { "tel": "02-000-0000", "courier": "CJGLS", "ship_fee": 3000, "free_over": 30000, "back_fee": 3000, "wing_ids": { "2": "wing" } } }));
        let body = json!({
            "photos": [photo], "price": 18900, "cprice": 20000, "origin": "중국산", "option_name": "색", "options": [{ "name": "베이지", "extra": 0, "stock": 5 }, { "name": "그레이", "extra": 1000, "stock": 3 }],
            "desc": "두꺼운 <캔버스>예요", "stores": [1, 2], "cats": { "naver": { "id": "500", "path": "가구 > 정리함" }, "coupang": { "id": "600", "path": "홈 > 정리함" } },
        });
        b.call("reg.save", json!({ "name": "캔버스 빨래 바구니", "body": body }))["id"].as_i64().unwrap()
    }

    fn state(b: &Bench, id: i64, store: usize) -> Value {
        b.call("reg.get", json!({ "id": id }))["listings"][store - 1].clone()
    }

    #[test]
    fn nothing_paid_runs_before_it_is_added() {
        let b = Bench::new();
        assert_eq!(b.app.call("reg.list", &json!({})).unwrap_err(), user("error.not_added"));
        b.call("features.set", json!({ "id": "register", "on": true }));
        b.call("reg.list", json!({}));
        assert_eq!(b.app.call("sell.orders", &json!({})).unwrap_err(), user("error.not_added"));
        let names: Vec<_> = crate::subs::FEATURES.iter().map(|f| f.1).collect();
        assert!(names.iter().all(|n| crate::app::METHODS.iter().any(|m| m.starts_with(n))));
    }

    #[test]
    fn puts_a_product_at_both_marketplaces() {
        let (b, m) = bench();
        let id = product(&b);
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 1 })), json!({ "ok": true, "state": "ok", "shop_no": "22", "there": "on", "selling": false, "left_tags": [] }));
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["state"], "wait");
        let n = lock(&m).body("external/v2/products")["originProduct"].clone();
        assert_eq!((&n["salePrice"], &n["stockQuantity"], &n["leafCategoryId"]), (&json!(18900), &json!(8), &json!("500")));
        assert_eq!(n["images"]["representativeImage"]["url"], "https://shop-phinf.pstatic.net/1.png");
        assert!(n["detailContent"].as_str().unwrap().contains("두꺼운 &lt;캔버스&gt;예요"));
        assert_eq!(n["deliveryInfo"]["deliveryFee"], json!({ "deliveryFeeType": "CONDITIONAL_FREE", "baseFee": 3000, "freeConditionalAmount": 30000, "deliveryFeePayType": "PREPAID" }));
        assert_eq!((&n["deliveryInfo"]["claimDeliveryInfo"]["shippingAddressId"], &n["detailAttribute"]["originAreaInfo"]), (&json!(7), &json!({ "originAreaCode": "04", "content": "중국산" })));
        assert!(n["detailAttribute"]["sellerCodeInfo"]["sellerManagementCode"].as_str().unwrap().len() <= 20);
        let c = lock(&m).body("marketplace/seller-products");
        assert_eq!((&c["deliveryChargeType"], &c["returnCenterCode"], &c["outboundShippingPlaceCode"], &c["vendorId"]), (&json!("CONDITIONAL_FREE"), &json!("1000274592"), &json!(74010), &json!("A00012345")));
        let i = &c["items"][1];
        assert_eq!((&i["itemName"], &i["salePrice"], &i["maximumBuyCount"]), (&json!("그레이"), &json!(21000), &json!(3)));
        assert_eq!(i["attributes"], json!([{ "attributeTypeName": "색상", "attributeValueName": "그레이" }, { "attributeTypeName": "수량", "attributeValueName": "1개" }]));
        assert_eq!(i["notices"].as_array().unwrap().iter().map(|n| n["content"].as_str().unwrap()).collect::<Vec<_>>(), ["캔버스 빨래 바구니", "02-000-0000", crate::reg::SEE_PAGE]);
        assert_eq!(i["images"][0]["vendorPath"], format!("https://img.shop.example/goods/{}", b.hosting.names()[0]));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!((lock(&m).pictures, b.hosting.names().len()), (1, 1), "one picture goes up once to each");
    }

    fn market_of(b: &Bench) -> String {
        b.store()["market"].as_str().unwrap().into()
    }

    /// A bench with one store only. Its number is 1.
    fn alone(keys: Value) -> (Bench, Arc<Mutex<Market>>, i64) {
        let b = Bench::new();
        b.call("stores.connect", keys);
        let market = Arc::new(Mutex::new(Market { category: json!({ "id": "500" }), left: 5, hosting: b.hosting.clone(), ..Default::default() }));
        let m = market.clone();
        b.answers(move |r| lock(&m).answer(r));
        for id in ["register", "page", "sell"] {
            b.call("features.set", json!({ "id": id, "on": true }));
        }
        let id = product(&b);
        b.call("seller.save", json!({ "seller": { "wing_ids": { "1": "wing" } } }));
        if market_of(&b) == "coupang" {
            b.call("photos.host", host_args());
        }
        (b, market, id)
    }

    #[test]
    fn each_marketplace_works_without_the_other() {
        for (keys, other) in [(coupang_args(), "external/"), (naver_args(), "v2/providers/")] {
            let (b, m, id) = alone(keys);
            assert_eq!(b.call("reg.send", json!({ "id": id, "store": 1 }))["ok"], true);
            let photo = b.call("photos.add", json!({ "data": PIXEL, "w": 1, "h": 1, "thumb": PIXEL }))["id"].clone();
            let mut body = b.call("reg.get", json!({ "id": id }))["body"].clone();
            body["page"] = json!({ "id": 0, "photos": [photo] });
            b.call("reg.save", json!({ "id": id, "name": "캔버스 빨래 바구니", "body": body }));
            assert_eq!(b.call("reg.swap", json!({ "id": id, "store": 1 }))["ok"], true);
            for call in ["sell.collect", "sell.orders", "sell.profit"] {
                b.call(call, json!({}));
            }
            let m = lock(&m);
            assert!(!m.sent.iter().any(|s| s.0.split(' ').nth(1).unwrap().starts_with(other)), "nothing goes to the other one");
            assert_eq!(b.hosting.names().len(), if other == "external/" { 2 } else { 0 });
        }
    }

    fn made(m: &Arc<Mutex<Market>>) -> Option<Value> {
        lock(m).sent.iter().rev().find(|s| s.0.ends_with("marketplace/seller-products")).map(|s| s.1.clone())
    }

    fn place(b: &Bench, place: &str) {
        b.call("seller.save", json!({ "seller": { "photo_place": place } }));
    }

    #[test]
    fn coupang_waits_for_the_photos_to_have_addresses() {
        let (b, m, id) = alone(coupang_args());
        let send = || b.app.call("reg.send", &json!({ "id": id, "store": 1 }));
        for (fail, why) in [(Fail::Offline, "host_offline"), (Fail::Plain, "host_plain"), (Fail::Cert, "host_cert"), (Fail::Login, "host_login"), (Fail::Folder, "host_folder"), (Fail::Refused, "host_refused")] {
            lock(&b.hosting.0).1 = Some(fail);
            assert_eq!(send().unwrap_err(), user(format!("error.{why}")));
        }
        for (chosen, why) in [("", "need_photo_place"), ("naver", "need_photo_place"), ("paste", "need_address")] {
            place(&b, chosen);
            assert_eq!(send().unwrap_err(), user(format!("error.{why}")));
        }
        assert_eq!(made(&m), None, "no product without its photos");
        let photo = b.call("reg.get", json!({ "id": id }))["body"]["photos"][0].to_string();
        for bad in ["ftp://a.com/1.jpg", "https://a.com", "https://localhost/1.jpg", "https://a.com:8080/1.jpg", "https://a:b@a.com/1.jpg", "https://a.com/1 2.jpg", &format!("https://a.com/{}", "1".repeat(200))] {
            assert_eq!(b.app.call("photos.paste", &json!({ "addresses": { &photo: bad } })).unwrap_err(), user("error.photo_address"), "{bad}");
        }
        b.call("photos.paste", json!({ "addresses": { &photo: "https://a.com/1.jpg" } }));
        assert_eq!(b.call("photos.thumbs", json!({ "ids": [photo.parse::<i64>().unwrap()] }))["photos"][0]["address"], "https://a.com/1.jpg");
        send().unwrap();
        assert_eq!(made(&m).unwrap()["items"][0]["images"][0]["vendorPath"], "https://a.com/1.jpg");
        // The hosting again: an address from somewhere else does not count as there.
        place(&b, "ftp");
        send().unwrap();
        assert_eq!(made(&m).unwrap()["items"][0]["images"][0]["vendorPath"], format!("https://img.shop.example/goods/{}", b.hosting.names()[0]));
    }

    #[test]
    fn photos_for_coupang_can_be_at_naver_without_a_product_there() {
        let (b, m) = bench();
        let id = product(&b);
        place(&b, "naver");
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(made(&m).unwrap()["items"][0]["images"][0]["vendorPath"], "https://shop-phinf.pstatic.net/1.png");
        assert_eq!((b.hosting.names().len(), lock(&m).sent.iter().any(|s| s.0.ends_with("external/v2/products"))), (0, false));
    }

    #[test]
    fn a_send_that_counted_as_cut_off_leaves_the_next_one_alone() {
        for (next, left) in [("state = 'unsure'", None), ("state = 'wait', market_no = '900', sent_at = sent_at + 1000", Some("wait")), ("sent_at = sent_at + 1000", Some("sending"))] {
            let (b, m, id) = alone(coupang_args());
            let (app, market) = (b.app.clone(), m.clone());
            b.answers(move |r| {
                if r.url.contains("external-vendor-sku-codes") {
                    app.db().unwrap().execute(&format!("UPDATE listings SET {next}"), []).unwrap();
                }
                lock(&market).answer(r)
            });
            assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.sending"));
            assert_eq!(made(&m), None);
            assert_eq!(b.call("reg.get", json!({ "id": id }))["listings"][0]["state"].as_str(), left);
        }
    }

    #[test]
    fn photos_go_up_again_when_the_hosting_changes() {
        let (b, m, id) = alone(coupang_args());
        let send = || b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap();
        send();
        send();
        assert_eq!(b.hosting.names().len(), 1);
        let mut other = host_args();
        other["ftp"] = json!("ftp.other.example");
        b.call("photos.host", other);
        send();
        assert_eq!(b.hosting.names().len(), 2, "the address is the same, and the photo is not there yet");
        b.call("photos.host_leave", json!({}));
        place(&b, "paste");
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.need_address"));
        drop(m);
    }

    #[test]
    fn a_hosting_is_kept_only_when_a_photo_opens_there() {
        let (b, m) = bench();
        let kept = || b.call("state", json!({}))["seller"]["photo_host"].clone();
        let first = kept();
        assert_eq!((&first["web"], &first["pass"]), (&json!("https://img.shop.example/goods"), &Value::Null));
        assert_eq!(b.hosting.names().len(), 0, "the dot is taken away");
        let with = |change: Value| {
            let mut args = host_args();
            for (k, v) in change.as_object().unwrap() {
                args[k] = v.clone();
            }
            b.app.call("photos.host", &args).map_err(|e| e.1)
        };
        for (change, why) in [
            (json!({ "user": "" }), "host_fields"),
            (json!({ "dir": "/a\r\nDELE x" }), "host_fields"),
            (json!({ "pass": "", "ftp": "ftp.other.example" }), "host_fields"),
            (json!({ "web": "img.shop.example" }), "host_address"),
            (json!({ "web": "https://img.shop.example/a?b=" }), "host_address"),
        ] {
            assert_eq!(with(change), Err(format!("error.{why}")));
        }
        lock(&m).next.push(("goods/", 200, json!("<html>")));
        assert_eq!(with(json!({ "dir": "/other" })), Err("error.host_web".into()));
        lock(&m).shows_missing = true;
        assert_eq!(with(json!({ "dir": "/other" })), Err("error.host_web".into()));
        lock(&m).shows_missing = false;
        b.call("seller.save", json!({ "seller": { "photo_host": { "web": "https://evil.example" } } }));
        assert_eq!(kept(), first);
        // The kept password goes on being used for the same place.
        with(json!({ "pass": "", "name": "카페24" })).unwrap();
        assert_eq!(kept()["name"], "카페24");
        // One kept for another place is not used, wherever it came from.
        let secret = lock(&b.secrets)["photo_host"].replace("ftp.shop.example", "ftp.other.example");
        let own = lock(&b.secrets).insert("photo_host".into(), secret).unwrap();
        assert_eq!(with(json!({ "pass": "" })), Err("error.host_login".into()));
        lock(&b.secrets).insert("photo_host".into(), own);
        b.call("photos.host_leave", json!({}));
        assert_eq!((kept(), lock(&b.secrets).get("photo_host").cloned()), (Value::Null, None));
    }

    const VENDOR_ITEM: &str = "PUT v2/providers/seller_api/apis/api/v1/marketplace/vendor-items/";

    fn turn(b: &Bench, id: i64, store: i64, on: bool) -> Value {
        b.call("reg.sale", json!({ "id": id, "store": store, "on": on }))
    }

    #[test]
    fn goes_to_the_stores_without_being_sold_yet() {
        let (b, m) = bench();
        let id = product(&b);
        let send = |store| b.call("reg.send", json!({ "id": id, "store": store, "hold": true }));
        assert_eq!((send(1)["there"].clone(), send(2)["there"].clone()), (json!("off"), json!("held")));
        assert_eq!(lock(&m).body("change-status"), json!({ "statusType": "SUSPENSION" }));
        assert_eq!(lock(&m).body("marketplace/seller-products")["requested"], false);
        lock(&m).status = "임시저장";
        b.call("reg.look", json!({ "id": id }));
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 2)["there"]), (&json!("off"), &json!("held")));
        // Changed and sent again it still waits for the seller, and a new detail page does not start it either.
        assert_eq!(send(2)["there"], "held");
        assert_eq!((turn(&b, id, 1, true)["there"].clone(), turn(&b, id, 2, true)["state"].clone()), (json!("on"), json!("wait")));
        assert_eq!(lock(&m).count("PUT v2/providers/seller_api/apis/api/v1/marketplace/seller-products/33/approvals"), 1);
        // One that sells already is not held back.
        send(1);
        assert_eq!(state(&b, id, 1)["there"], "on");
    }

    #[test]
    fn says_so_when_a_new_product_could_not_be_stopped() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).deaf = true;
        let r = b.call("reg.send", json!({ "id": id, "store": 1, "hold": true }));
        assert_eq!((&r["ok"], &r["there"], &r["selling"]), (&json!(true), &json!("on"), &json!(true)));
        assert_eq!(turn(&b, id, 1, false)["trouble"]["code"], "refused");
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 1)["state"]), (&json!("on"), &json!("ok")));
    }

    #[test]
    fn a_new_product_whose_answer_was_lost_is_found_and_stopped() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).next.push(("external/v2/products", 0, json!({})));
        b.call("reg.send", json!({ "id": id, "store": 1, "hold": true }));
        assert_eq!((&state(&b, id, 1)["state"], &state(&b, id, 1)["wish"]), (&json!("unsure"), &json!("hold")));
        b.sql("UPDATE listings SET checked_at = 0");
        follow(&b.app).unwrap();
        let l = state(&b, id, 1);
        assert_eq!((&l["state"], &l["there"], &l["wish"], &l["shop_no"]), (&json!("ok"), &json!("off"), &json!("off"), &json!("22")));
        assert_eq!(lock(&m).count("PUT external/v1/products/origin-products/11/change-status"), 1);
        assert!(lock(&b.notices).is_empty());
        // Cut off after Naver took it, and Naver does not stop it: the seller is told.
        b.sql("UPDATE listings SET state = 'sending', sent_at = sent_at - 1000, market_no = '', wish = 'hold', there = '', checked_at = 0");
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["statusType"] = json!("SALE");
        lock(&m).deaf = true;
        follow(&b.app).unwrap();
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 1)["wish"]), (&json!("on"), &json!("hold")));
        assert_eq!(lock(&b.notices)[0]["key"], "notice.selling");
        lock(&m).deaf = false;
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(state(&b, id, 1)["there"], "off");
    }

    #[test]
    fn a_new_page_does_not_forget_that_it_must_not_be_sold() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).deaf = true;
        b.call("reg.send", json!({ "id": id, "store": 1, "hold": true }));
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["page"] = json!({ "id": 0, "photos": p["body"]["photos"] });
        b.call("reg.save", p);
        b.call("reg.swap", json!({ "id": id, "store": 1 }));
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 1)["wish"]), (&json!("on"), &json!("hold")));
        lock(&m).deaf = false;
        b.sql("UPDATE listings SET checked_at = 0");
        follow(&b.app).unwrap();
        assert_eq!(state(&b, id, 1)["there"], "off");
    }

    #[test]
    fn what_sold_before_a_lost_product_was_found_is_not_undone() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).next.push(("external/v2/products", 0, json!({})));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.look", json!({ "id": id }));
        {
            let mut m = lock(&m);
            let o = &mut m.naver_product.as_mut().unwrap()["originProduct"];
            o["detailAttribute"]["optionInfo"]["optionCombinations"][0]["stockQuantity"] = json!(1);
            o["salePrice"] = json!(17000);
        }
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let o = lock(&m).naver_product.clone().unwrap()["originProduct"].clone();
        assert_eq!((&o["detailAttribute"]["optionInfo"]["optionCombinations"][0]["stockQuantity"], &o["salePrice"]), (&json!(1), &json!(17000)));
    }

    #[test]
    fn a_deleted_product_stays_deleted_when_making_it_again_was_cut_off() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&m).status = "상품삭제";
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(state(&b, id, 2)["there"], "gone");
        let (app, market) = (b.app.clone(), m.clone());
        b.answers(move |r| {
            if r.url.contains("external-vendor-sku-codes") {
                app.db().unwrap().execute("UPDATE listings SET state = 'unsure' WHERE state = 'sending'", []).unwrap();
            }
            lock(&market).answer(r)
        });
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 2 })).unwrap_err(), user("error.sending"));
        assert_eq!((&state(&b, id, 2)["there"], &state(&b, id, 2)["state"]), (&json!("gone"), &json!("ok")));
    }

    #[test]
    fn a_store_that_waits_is_not_asked_for_its_products() {
        let (b, _m) = bench();
        let whole = || b.call("reg.naver_products", json!({ "store": 1 }))["whole"].clone();
        let before = whole();
        b.sql("INSERT INTO stores (id, market, account, name, state, checked_at) VALUES (9, 'coupang', 'A9', '기다리는 점', 'wait', 0)");
        assert_eq!((before, whole()), (json!(true), json!(false)), "what it already has is not known");
        assert_eq!(b.app.call("stores.recent", &json!({ "id": 9 })).unwrap_err(), user("error.waits"));
    }

    #[test]
    fn a_deleted_product_made_again_is_found_even_days_later() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        lock(&m).naver_product = None;
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(state(&b, id, 1)["there"], "gone");
        // Asked for once more, then made.
        lock(&m).next = vec![("external/v2/products", 404, json!({ "code": "NOT_FOUND" })), ("external/v2/products", 0, json!({}))];
        b.call("reg.send", json!({ "id": id, "store": 1, "hold": true }));
        assert_eq!((&state(&b, id, 1)["state"], &state(&b, id, 1)["there"], &state(&b, id, 1)["shop_no"]), (&json!("unsure"), &json!(""), &json!("")));
        b.sql("UPDATE listings SET checked_at = 0, sent_at = sent_at - 900000");
        follow(&b.app).unwrap();
        assert_eq!((&state(&b, id, 1)["there"], &lock(&m).naver_product.as_ref().unwrap()["originProduct"]["statusType"]), (&json!("off"), &json!("SUSPENSION")));
    }

    #[test]
    fn an_option_approved_after_a_stop_is_told_and_the_stopped_ones_are_remembered() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        (lock(&m).status, lock(&m).approved) = ("승인완료", true);
        b.call("reg.look", json!({ "id": id }));
        turn(&b, id, 2, false);
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["options"].as_array_mut().unwrap().push(json!({ "name": "블랙", "extra": 0, "stock": 4 }));
        b.call("reg.save", p);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&b.notices).clear();
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(lock(&b.notices).iter().map(|n| n["key"].clone()).collect::<Vec<_>>(), ["notice.selling"]);
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 1)["rest"]), (&json!("on"), &json!(true)));
        turn(&b, id, 2, false);
        assert_eq!(lock(&m).stopped.len(), 3);
        assert_eq!(turn(&b, id, 2, true)["every"], 3, "the seller may have stopped some of them meanwhile");
        b.call("reg.sale", json!({ "id": id, "store": 2, "on": true, "every": true }));
        assert!(lock(&m).stopped.is_empty());
        assert_eq!(state(&b, id, 1)["rest"], false);
    }

    #[test]
    fn an_option_the_seller_stopped_at_coupang_does_not_start_unasked() {
        for looked in [true, false] {
            let (b, m) = bench();
            let id = product(&b);
            b.call("reg.send", json!({ "id": id, "store": 2 }));
            lock(&m).status = "승인완료";
            b.call("reg.look", json!({ "id": id }));
            turn(&b, id, 2, false);
            lock(&m).stopped = vec!["700".into()];
            if looked {
                b.call("reg.look", json!({ "id": id }));
            }
            turn(&b, id, 2, false);
            let r = turn(&b, id, 2, true);
            assert_eq!((&r["every"], &r["there"]), (&json!(2), &json!("off")));
            assert_eq!(lock(&m).stopped.len(), 2, "nothing starts before the seller answers");
            // One of them does not start: it can still be started from here.
            lock(&m).next.push(("/701/sales/resume", 400, json!({ "code": "ERROR", "message": "실패" })));
            b.call("reg.sale", json!({ "id": id, "store": 2, "on": true, "every": true }));
            let l = state(&b, id, 1);
            assert_eq!((&l["there"], &l["rest"], &l["wish"]), (&json!("on"), &json!(true), &json!("")));
            turn(&b, id, 2, true);
            assert!(lock(&m).stopped.is_empty());
        }
    }

    #[test]
    fn asks_before_it_starts_options_the_seller_may_have_stopped() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&m).status = "승인완료";
        b.call("reg.look", json!({ "id": id }));
        let moved = |m: &Market| m.sent.iter().filter(|s| s.0.starts_with(VENDOR_ITEM)).count();
        // Stopped here, started again at Coupang, then stopped there one by one: what was remembered no longer holds.
        turn(&b, id, 2, false);
        lock(&m).stopped.clear();
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(state(&b, id, 1)["wish"], "");
        lock(&m).stopped = vec!["700".into(), "701".into()];
        b.call("reg.look", json!({ "id": id }));
        let before = moved(&lock(&m));
        let r = turn(&b, id, 2, true);
        assert_eq!((&r["every"], &r["there"], moved(&lock(&m))), (&json!(2), &json!("off"), before));
        let r = b.call("reg.sale", json!({ "id": id, "store": 2, "on": true, "every": true }));
        assert_eq!((&r["sure"], &r["there"], moved(&lock(&m))), (&json!(true), &json!("on"), before + 2));
        // The first option stops, the second does not: trying again stops the rest, and both start together.
        lock(&m).next.push(("/701/sales/stop", 400, json!({ "code": "ERROR", "message": "실패" })));
        assert_eq!(turn(&b, id, 2, false)["ok"], false);
        assert_eq!(turn(&b, id, 2, false)["there"], "off");
        turn(&b, id, 2, true);
        assert!(lock(&m).stopped.is_empty());
    }

    #[test]
    fn a_product_sent_back_while_it_sells_is_not_called_unsold() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        (lock(&m).approved, lock(&m).status) = (true, "승인반려");
        b.call("reg.look", json!({ "id": id }));
        assert_eq!((&state(&b, id, 1)["state"], &state(&b, id, 1)["there"]), (&json!("bad"), &json!("on")));
        let r = b.call("reg.send", json!({ "id": id, "store": 2, "hold": true }));
        assert_eq!((&r["state"], &r["there"], &r["selling"], &lock(&m).body("marketplace/seller-products")["requested"]), (&json!("wait"), &json!("on"), &json!(true), &json!(true)));
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(turn(&b, id, 2, false)["there"], "off");
        assert_eq!(state(&b, id, 1)["state"], "bad", "stopping it does not make it approved");
    }

    #[test]
    fn a_kept_product_starts_only_when_the_seller_asks() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2, "hold": true }));
        lock(&m).status = "임시저장";
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["page"] = json!({ "id": 0, "photos": p["body"]["photos"] });
        b.call("reg.save", p);
        let r = b.call("reg.swap", json!({ "id": id, "store": 2 }));
        assert_eq!((&r["there"], &lock(&m).body("marketplace/seller-products")["requested"]), (&json!("held"), &json!(false)));
        // Asked for long after it was kept: Coupang may still call it kept for a moment.
        b.sql("UPDATE listings SET sent_at = 1");
        turn(&b, id, 2, true);
        lock(&m).status = "임시저장";
        b.call("reg.look", json!({ "id": id }));
        assert_eq!((&state(&b, id, 1)["state"], &state(&b, id, 1)["there"]), (&json!("wait"), &json!("")));
    }

    #[test]
    fn a_deleted_product_does_not_hide_the_one_made_after_it() {
        let (b, m) = bench();
        let id = product(&b);
        let made = |m: &Market| m.count("POST v2/providers/seller_api/apis/api/v1/marketplace/seller-products");
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&m).deleted = true;
        b.sql("UPDATE listings SET state = 'unsure', market_no = '', sent_at = sent_at - 1000");
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(made(&lock(&m)), 1);
        // It counted as deleted under other keys: it is asked for once more before another is made.
        b.sql("UPDATE listings SET there = 'gone'");
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(made(&lock(&m)), 1);
        b.sql("UPDATE listings SET there = 'gone'");
        lock(&m).next.push(("seller-products/33", 503, json!({})));
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 2 })).unwrap_err(), user("error.no_answer"));
    }

    #[test]
    fn an_answer_written_elsewhere_is_not_undone() {
        let (b, _) = bench();
        let id = product(&b);
        b.call("seller.save", json!({ "seller": { "wing_ids": { "9": "other" } } }));
        b.call("seller.save", json!({ "seller": { "ship_days": 2 } }));
        let s = b.call("reg.get", json!({ "id": id }))["seller"].clone();
        assert_eq!((&s["tel"], &s["ship_days"], &s["wing_ids"]), (&json!("02-000-0000"), &json!(2), &json!({ "2": "wing", "9": "other" })));
    }

    #[test]
    fn starts_only_the_options_it_stopped() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(turn_error(&b, id, 2), user("error.not_selling"));
        assert_eq!(state(&b, id, 1)["state"], "wait", "a refused try changes nothing");
        lock(&m).status = "승인완료";
        lock(&m).stopped = vec!["701".into()];
        b.call("reg.look", json!({ "id": id }));
        assert_eq!((&state(&b, id, 1)["state"], &state(&b, id, 1)["there"]), (&json!("ok"), &json!("on")));
        assert_eq!(turn(&b, id, 2, false)["there"], "off");
        assert_eq!(turn(&b, id, 2, true)["there"], "on");
        let sent: Vec<String> = lock(&m).sent.iter().filter_map(|s| s.0.strip_prefix(VENDOR_ITEM).map(String::from)).collect();
        assert_eq!(sent, ["700/sales/stop", "700/sales/resume"], "the seller had stopped 701 at Coupang");
        lock(&m).next.push(("/700/sales/stop", 400, json!({ "code": "ERROR", "message": "판매중지에 실패했습니다" })));
        let r = turn(&b, id, 2, false);
        assert_eq!((&r["trouble"]["words"], &state(&b, id, 1)["there"]), (&json!("판매중지에 실패했습니다"), &json!("on")));
        lock(&m).left = 0;
        b.call("reg.look", json!({ "id": id }));
        assert_eq!(state(&b, id, 1)["there"], "out");
    }

    fn turn_error(b: &Bench, id: i64, store: i64) -> crate::rpc::Fault {
        b.app.call("reg.sale", &json!({ "id": id, "store": store, "on": false })).unwrap_err()
    }

    #[test]
    fn what_was_stopped_or_deleted_at_a_store_is_seen_here() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["statusType"] = json!("SUSPENSION");
        assert_eq!(b.call("reg.look", json!({})), json!({ "changed": 0, "failed": 0 }), "asked about a moment ago");
        b.sql("UPDATE listings SET checked_at = 0");
        follow(&b.app).unwrap();
        assert_eq!(state(&b, id, 1)["there"], "off");
        // A store that does not answer says nothing about its products.
        lock(&m).next.push(("origin-products/11", 503, json!({})));
        assert_eq!(b.call("reg.look", json!({ "id": id }))["failed"], 1);
        assert_eq!(state(&b, id, 1)["there"], "off");
        (lock(&m).naver_product, lock(&m).status) = (None, "상품삭제");
        b.call("reg.look", json!({ "id": id }));
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 2)["there"]), (&json!("gone"), &json!("gone")));
        assert_eq!(turn_error(&b, id, 1), user("error.not_there"));
        // Sent again, each becomes a new product.
        let made = |m: &Market| (m.count("POST external/v2/products"), m.count("POST v2/providers/seller_api/apis/api/v1/marketplace/seller-products"));
        assert_eq!(made(&lock(&m)), (1, 1));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(made(&lock(&m)), (2, 2));
        assert_eq!((&state(&b, id, 1)["there"], &state(&b, id, 2)["state"]), (&json!("on"), &json!("wait")));
    }

    #[test]
    fn coupang_gets_the_answers_it_would_otherwise_be_given_for_the_seller() {
        let (b, m) = bench();
        let id = product(&b);
        let send = |store| b.call("reg.send", json!({ "id": id, "store": store }));
        send(2);
        let plain = lock(&m).body("marketplace/seller-products");
        assert_eq!((&plain["remoteAreaDeliverable"], &plain["items"][0]["taxType"], &plain["items"][0]["emptyBarcode"]), (&json!("N"), &json!("TAX"), &json!(true)));
        // Set at Coupang and not answered here: it stays.
        {
            let mut m = lock(&m);
            let live = m.coupang_product.as_mut().unwrap();
            live["remoteAreaDeliverable"] = json!("Y");
            for (k, v) in [("taxType", json!("FREE")), ("barcode", json!("8801234567893")), ("emptyBarcode", json!(false)), ("parallelImported", json!("PARALLEL_IMPORTED"))] {
                live["items"][0][k] = v;
            }
        }
        send(2);
        let kept = lock(&m).body("marketplace/seller-products");
        let i = &kept["items"][0];
        assert_eq!((&kept["remoteAreaDeliverable"], &i["taxType"], &i["barcode"], &i["emptyBarcode"], &i["parallelImported"]), (&json!("Y"), &json!("FREE"), &json!("8801234567893"), &json!(false), &json!("PARALLEL_IMPORTED")));
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["seller"]["remote"] = json!(false);
        b.call("seller.save", json!({ "seller": p["seller"] }));
        p["body"]["tax_free"] = json!(true);
        p["body"]["options"][1]["barcode"] = json!("8801234567890");
        b.call("reg.save", p.clone());
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 2 })).unwrap_err(), user("error.barcode"));
        p["body"]["options"][1]["barcode"] = json!("036000291452");
        b.call("reg.save", p);
        send(2);
        let said = lock(&m).body("marketplace/seller-products");
        assert_eq!((&said["remoteAreaDeliverable"], &said["items"][1]["taxType"], &said["items"][1]["barcode"], &said["items"][1]["emptyBarcode"]), (&json!("N"), &json!("FREE"), &json!("036000291452"), &json!(false)));
        send(1);
        assert_eq!(lock(&m).body("external/v2/products")["originProduct"]["detailAttribute"]["taxType"], "DUTYFREE");
    }

    #[test]
    fn a_sold_out_product_is_written_as_one_on_sale() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        for (there, sent) in [("OUTOFSTOCK", "SALE"), ("SUSPENSION", "SUSPENSION")] {
            lock(&m).naver_product.as_mut().unwrap()["originProduct"]["statusType"] = json!(there);
            b.call("reg.send", json!({ "id": id, "store": 1 }));
            assert_eq!(lock(&m).body("origin-products/11")["originProduct"]["statusType"], sent);
        }
    }

    #[test]
    fn asks_only_what_the_options_do_not_answer() {
        let (b, _) = bench();
        let id = product(&b);
        let asks = || b.call("reg.asks", json!({ "id": id, "store": 2 }));
        assert_eq!(asks()["attrs"], json!([]));
        assert_eq!(asks()["notices"][0]["rows"][1], json!({ "name": "A/S 책임자와 전화번호", "value": "02-000-0000" }));
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["options"] = json!([]);
        p["body"]["stock"] = json!(3);
        b.call("reg.save", p.clone());
        assert_eq!(asks()["attrs"][0]["name"], "색상");
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 2 })).unwrap_err(), user("error.need_attr"));
        p["body"]["attrs"] = json!({ "색상": "베이지" });
        b.call("reg.save", p);
        assert_eq!((asks()["attrs"][0]["name"].clone(), b.call("reg.send", json!({ "id": id, "store": 2 }))["ok"].clone()), (json!("색상"), json!(true)));
    }

    /// Changes the product's body as the screen does.
    fn rewrite(b: &Bench, id: i64, f: impl FnOnce(&mut Value)) {
        let mut p = b.call("reg.get", json!({ "id": id }));
        f(&mut p["body"]);
        b.call("reg.save", p);
    }

    fn color_and_size(body: &mut Value) {
        body["option_name"] = json!("컬러");
        body["option_name2"] = json!("사이즈");
        body["options"] = json!([
            { "name": "화이트", "name2": "S", "extra": 0, "stock": 5 }, { "name": "화이트", "name2": "L", "extra": 2000, "stock": 4 }, { "name": "블랙", "name2": "S", "extra": 0, "stock": 3 }
        ]);
    }

    #[test]
    fn buyers_choose_by_color_and_size() {
        let (b, m) = bench();
        let id = product(&b);
        rewrite(&b, id, |body| {
            color_and_size(body);
            body["tags"] = json!(["빨래 바구니", "#수납함", "수납함", ""]);
        });
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        let detail = lock(&m).body("external/v2/products")["originProduct"]["detailAttribute"].clone();
        assert_eq!(detail["optionInfo"]["optionCombinationGroupNames"], json!({ "optionGroupName1": "컬러", "optionGroupName2": "사이즈" }));
        assert_eq!(detail["optionInfo"]["optionCombinations"][1], json!({ "optionName1": "화이트", "optionName2": "L", "price": 2000, "stockQuantity": 4, "usable": true }));
        assert_eq!(detail["seoInfo"]["sellerTags"], json!([{ "text": "빨래바구니" }, { "text": "수납함" }]));
        let c = lock(&m).body("marketplace/seller-products");
        let i = &c["items"][1];
        assert_eq!((&i["itemName"], &i["salePrice"], &i["searchTags"], &i["outboundShippingTimeDay"]), (&json!("화이트 / L"), &json!(22000), &json!(["빨래바구니", "수납함"]), &json!(2)));
        let attributes = i["attributes"].as_array().unwrap();
        assert!(attributes.contains(&json!({ "attributeTypeName": "색상", "attributeValueName": "화이트" })), "{attributes:?}");
        assert!(attributes.contains(&json!({ "attributeTypeName": "사이즈", "attributeValueName": "L", "exposed": "EXPOSED" })), "{attributes:?}");
        assert_eq!((&c["deliveryChargeOnReturn"], &c["returnCharge"]), (&json!(0), &json!(3000)), "the first delivery was paid for");
        rewrite(&b, id, |body| body["option_name2"] = json!("크기"));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        let own = lock(&m).body("marketplace/seller-products")["items"][1]["attributes"].clone();
        assert!(own.as_array().unwrap().iter().any(|a| a["attributeTypeName"] == "사이즈" && a["attributeValueName"] == "L"), "by the category's own word: {own}");
        rewrite(&b, id, |body| body["option_name"] = json!("소재"));
        assert_eq!(b.call("reg.asks", json!({ "id": id, "store": 2 }))["attrs"], json!([]), "the only open one takes it");
        rewrite(&b, id, |body| {
            body["options"] = json!([{ "name": "L", "extra": 0, "stock": 1 }]);
            body["option_name"] = json!("사이즈");
        });
        assert_eq!(b.call("reg.asks", json!({ "id": id, "store": 2 }))["attrs"][0]["name"], "색상", "a size is no color");
    }

    #[test]
    fn options_nobody_changed_here_stay_as_the_store_has_them() {
        let (b, m) = bench();
        let id = product(&b);
        rewrite(&b, id, color_and_size);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let row = |one: &str, two: &str, usable: bool| json!({ "id": 7, "optionName1": one, "optionName2": two, "price": 0, "stockQuantity": 2, "usable": usable });
        {
            let mut m = lock(&m);
            let o = &mut m.naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"];
            o["optionInfo"]["optionCustom"] = json!([{ "groupName": "각인", "usable": true }]);
            let rows = o["optionInfo"]["optionCombinations"].as_array_mut().unwrap();
            rows.iter_mut().enumerate().for_each(|(n, r)| r["id"] = json!(n + 1));
            rows[0]["usable"] = json!(false);
            rows.extend([row("그린", "S", true), row("그린", "L", false)]);
            o["seoInfo"] = json!({ "sellerTags": [{ "text": "정리함", "code": 3 }] });
        }
        let live = lock(&m).naver_product.clone().unwrap();
        rewrite(&b, id, |body| body["price"] = json!(17000));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let sent = |m: &Arc<Mutex<Market>>| lock(m).body("origin-products/11")["originProduct"].clone();
        assert_eq!(sent(&m)["detailAttribute"], live["originProduct"]["detailAttribute"]);
        rewrite(&b, id, |body| {
            body["options"][1]["stock"] = json!(9);
            body["tags"] = json!(["정리함", "바구니"]);
        });
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let o = sent(&m);
        let info = &o["detailAttribute"]["optionInfo"];
        let rows: Vec<_> = info["optionCombinations"].as_array().unwrap().iter().map(|r| (r["optionName1"].as_str().unwrap().to_string(), r["stockQuantity"].as_i64().unwrap(), r["usable"].as_bool().unwrap())).collect();
        let row = |name: &str, stock: i64, on: bool| (name.to_string(), stock, on);
        assert_eq!(rows, [row("화이트", 5, false), row("화이트", 9, true), row("블랙", 3, true), row("그린", 2, true), row("그린", 2, false)]);
        assert_eq!(info["optionCustom"][0]["groupName"], "각인");
        assert_eq!(o["detailAttribute"]["seoInfo"]["sellerTags"], json!([{ "text": "정리함", "code": 3 }, { "text": "바구니" }]));
    }

    /// A product at Naver whose options are then changed there.
    fn at_naver(options: Value) -> (Bench, Arc<Mutex<Market>>, i64) {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"]["optionInfo"] = options;
        (b, m, id)
    }

    fn combined(rows: &[(&str, &str, i64)]) -> Value {
        let rows = rows.iter().enumerate().map(|(n, (one, two, stock))| {
            let mut row = json!({ "id": n + 1, "optionName1": one, "price": 0, "stockQuantity": stock, "usable": true });
            if !two.is_empty() {
                row["optionName2"] = json!(two);
            }
            row
        });
        json!({ "optionCombinationGroupNames": { "optionGroupName1": "컬러 선택" }, "optionCombinations": rows.collect::<Vec<_>>() })
    }

    /// Sends to Naver and gives what went there, or why nothing did.
    fn resend(b: &Bench, m: &Arc<Mutex<Market>>, id: i64) -> Result<Value, crate::rpc::Fault> {
        b.app.call("reg.send", &json!({ "id": id, "store": 1 })).map(|_| lock(m).body("origin-products/11")["originProduct"].clone())
    }

    #[test]
    fn options_made_again_at_the_store_are_not_put_back() {
        let options = combined(&[("베이지", "S", 4), ("베이지", "L", 6)]);
        let (b, m, id) = at_naver(options.clone());
        rewrite(&b, id, |body| body["price"] = json!(17000));
        let o = resend(&b, &m, id).unwrap();
        assert_eq!((&o["salePrice"], &o["detailAttribute"]["optionInfo"]), (&json!(17000), &options));
        rewrite(&b, id, |body| body["options"][0]["stock"] = json!(1));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.option_gone"));
        rewrite(&b, id, |body| body["options"].as_array_mut().unwrap().push(json!({ "name": "카키", "extra": 0, "stock": 1 })));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.store_options"));
        assert_eq!(state(&b, id, 1)["state"], "ok");
    }

    #[test]
    fn an_option_swapped_at_the_store_stays_swapped() {
        let (b, m, id) = at_naver(combined(&[("베이지", "", 5), ("그린", "", 7)]));
        rewrite(&b, id, |body| body["options"][0]["stock"] = json!(2));
        let rows = |o: &Value| o["detailAttribute"]["optionInfo"]["optionCombinations"].as_array().unwrap().iter().map(|r| (r["optionName1"].as_str().unwrap().to_string(), r["stockQuantity"].as_i64().unwrap())).collect::<Vec<_>>();
        let of = |all: &[(&str, i64)]| all.iter().map(|(n, s)| (n.to_string(), *s)).collect::<Vec<_>>();
        let o = resend(&b, &m, id).unwrap();
        assert_eq!((rows(&o), &o["stockQuantity"]), (of(&[("베이지", 2), ("그린", 7)]), &json!(9)));
        assert_eq!(o["detailAttribute"]["optionInfo"]["optionCombinationGroupNames"]["optionGroupName1"], "컬러 선택");
        rewrite(&b, id, |body| body["options"].as_array_mut().unwrap().push(json!({ "name": "카키", "extra": 0, "stock": 1 })));
        assert_eq!(rows(&resend(&b, &m, id).unwrap()), of(&[("베이지", 2), ("카키", 1), ("그린", 7)]));
        rewrite(&b, id, |body| body["options"] = json!([{ "name": "카키", "extra": 0, "stock": 1 }]));
        assert_eq!(rows(&resend(&b, &m, id).unwrap()), of(&[("카키", 1), ("그린", 7)]));
        rewrite(&b, id, |body| {
            body["option_name2"] = json!("사이즈");
            body["options"] = json!([{ "name": "카키", "name2": "S", "extra": 0, "stock": 1 }]);
        });
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.store_options"), "the green one is only at the store");
    }

    #[test]
    fn a_name_matched_to_the_store_keeps_what_sold_there() {
        let (b, m, id) = at_naver(combined(&[("샌드", "", 1), ("그레이", "", 3)]));
        rewrite(&b, id, |body| body["options"][0]["extra"] = json!(500));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.option_gone"));
        rewrite(&b, id, |body| body["options"][0]["name"] = json!("샌드"));
        let row = resend(&b, &m, id).unwrap()["detailAttribute"]["optionInfo"]["optionCombinations"][0].clone();
        assert_eq!((&row["id"], &row["price"], &row["stockQuantity"]), (&json!(1), &json!(500), &json!(1)));
    }

    #[test]
    fn one_name_told_apart_goes_as_two() {
        for old in [true, false] {
            let (b, m) = bench();
            let id = product(&b);
            rewrite(&b, id, |body| body["options"] = json!([{ "name": "빨강 / S", "extra": 0, "stock": 5 }]));
            b.call("reg.send", json!({ "id": id, "store": 1 }));
            lock(&m).naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"]["optionInfo"] = combined(&[("빨강 / S", "", 2)]);
            if old {
                b.sql("UPDATE listings SET sent = '{\"\":[18900,0],\"빨강 / S\":[0,5]}'");
            }
            rewrite(&b, id, |body| body["options"] = json!([{ "name": "빨강", "name2": "S", "extra": 0, "stock": 5 }, { "name": "파랑", "name2": "S", "extra": 0, "stock": 4 }]));
            let info = resend(&b, &m, id).unwrap()["detailAttribute"]["optionInfo"].clone();
            let rows: Vec<_> = info["optionCombinations"].as_array().unwrap().iter().map(|r| (r["optionName1"].clone(), r["optionName2"].clone(), r["stockQuantity"].clone())).collect();
            assert_eq!(rows, [(json!("빨강"), json!("S"), json!(2)), (json!("파랑"), json!("S"), json!(4))]);
            assert_eq!(info["optionCombinationGroupNames"].as_object().unwrap().len(), 2);
        }
    }

    #[test]
    fn a_stock_changed_here_reaches_every_form_of_options() {
        let bring = |info: Value, options: Value| {
            let (b, m) = bench();
            let id = product(&b);
            let mut p = b.call("reg.get", json!({ "id": id }));
            p["body"]["options"] = options;
            p["body"]["stock"] = json!(40);
            lock(&m).naver_product = Some(json!({ "originProduct": { "salePrice": 18900, "stockQuantity": 40, "detailAttribute": { "optionInfo": info } } }));
            let id = b.call("reg.save", json!({ "name": "티셔츠", "body": p["body"], "listed": { "store": 1, "market_no": "11", "shop_no": "22" } }))["id"].as_i64().unwrap();
            (b, m, id)
        };
        let simple = || json!({ "optionSimple": [{ "groupName": "색상", "name": "화이트", "usable": true }, { "groupName": "색상", "name": "블랙", "usable": true }] });
        // As 0.1.2 brought it: without its options.
        let (b, m, id) = bring(simple(), json!([]));
        rewrite(&b, id, |body| body["stock"] = json!(0));
        assert_eq!(resend(&b, &m, id).unwrap()["stockQuantity"], 0);

        let (b, m, id) = bring(simple(), json!([{ "name": "화이트", "stock": 40 }, { "name": "블랙", "stock": 40 }]));
        rewrite(&b, id, |body| body["options"][0]["stock"] = json!(7));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.store_options"));
        rewrite(&b, id, |body| body["options"][1]["stock"] = json!(7));
        let o = resend(&b, &m, id).unwrap();
        assert_eq!((&o["stockQuantity"], &o["detailAttribute"]["optionInfo"]), (&json!(7), &simple()));

        let standard = json!({ "standardOptionGroups": [{ "groupName": "색상" }], "optionStandards": [{ "optionName1": "화이트", "stockQuantity": 6, "usable": true }] });
        let (b, m, id) = bring(standard.clone(), json!([]));
        rewrite(&b, id, |body| body["stock"] = json!(3));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.store_stock"));
        let (b, m, id) = bring(standard, json!([{ "name": "화이트", "stock": 6 }]));
        rewrite(&b, id, |body| body["options"][0]["stock"] = json!(2));
        let o = resend(&b, &m, id).unwrap();
        assert_eq!((&o["stockQuantity"], &o["detailAttribute"]["optionInfo"]["optionStandards"][0]["stockQuantity"]), (&json!(2), &json!(2)));

        // Two ways to choose, brought by 0.1.2 as one name, then told apart here.
        let (b, m, id) = bring(combined(&[("화이트", "S", 3), ("화이트", "L", 4)]), json!([{ "name": "화이트 / S", "stock": 3 }, { "name": "화이트 / L", "stock": 4 }]));
        b.sql("UPDATE listings SET sent = '{\"\":[18900,40],\"화이트 / S\":[0,3],\"화이트 / L\":[0,4]}'");
        rewrite(&b, id, |body| body["options"] = json!([{ "name": "화이트", "name2": "S", "stock": 3 }, { "name": "화이트", "name2": "L", "stock": 9 }, { "name": "블랙", "name2": "S", "stock": 1 }]));
        let rows = resend(&b, &m, id).unwrap()["detailAttribute"]["optionInfo"]["optionCombinations"].clone();
        assert_eq!((&rows[0]["stockQuantity"], &rows[1]["stockQuantity"], &rows[1]["id"], &rows[2]["optionName1"]), (&json!(3), &json!(9), &json!(2), &json!("블랙")));
    }

    #[test]
    fn search_words_from_the_store_stay() {
        let (b, m, id) = at_naver(Value::Null);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"]["seoInfo"] = json!({ "sellerTags": [{ "text": "하나", "code": 1 }, { "text": "둘" }] });
        lock(&m).coupang_product.as_mut().unwrap()["items"][0]["searchTags"] = json!(["하나"]);
        let words = |b: &Bench, tags: Value| {
            rewrite(b, id, |body| body["tags"] = tags);
            b.call("reg.send", json!({ "id": id, "store": 2 }));
            (resend(b, &m, id).unwrap()["detailAttribute"]["seoInfo"]["sellerTags"].clone(), lock(&m).body("marketplace/seller-products")["items"][0]["searchTags"].clone())
        };
        assert_eq!(words(&b, json!(["셋"])), (json!([{ "text": "셋" }, { "text": "하나", "code": 1 }, { "text": "둘" }]), json!(["셋", "하나"])));
        assert_eq!(words(&b, json!([])), (json!([{ "text": "하나", "code": 1 }, { "text": "둘" }]), json!(["하나"])));
    }

    #[test]
    fn a_brand_goes_to_both_and_the_one_at_the_store_stays() {
        let (b, m) = bench();
        let id = product(&b);
        rewrite(&b, id, |body| body["brand"] = json!("초록 창고!"));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        let coupang = |m: &Arc<Mutex<Market>>| lock(m).body("marketplace/seller-products")["brand"].clone();
        assert_eq!(lock(&m).body("external/v2/products")["originProduct"]["detailAttribute"]["naverShoppingSearchInfo"], json!({ "brandName": "초록 창고!", "catalogMatchingYn": false }));
        assert_eq!(coupang(&m), "초록창고");
        let there = json!({ "brandName": "초록창고", "brandId": 7, "modelName": "바구니" });
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"]["naverShoppingSearchInfo"] = there.clone();
        lock(&m).coupang_product.as_mut().unwrap()["brand"] = json!("초록");
        rewrite(&b, id, |body| body["price"] = json!(17000));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!((resend(&b, &m, id).unwrap()["detailAttribute"]["naverShoppingSearchInfo"].clone(), coupang(&m)), (there, json!("초록")));
        rewrite(&b, id, |body| body["brand"] = json!("파랑"));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!((resend(&b, &m, id).unwrap()["detailAttribute"]["naverShoppingSearchInfo"].clone(), coupang(&m)), (json!({ "brandName": "파랑", "modelName": "바구니" }), json!("파랑")));
    }

    #[test]
    fn coupang_takes_a_hundred_letters_of_search_words() {
        let (b, m) = bench();
        let id = product(&b);
        let long = |n: usize| format!("{n}{}", "가".repeat(17));
        rewrite(&b, id, |body| body["tags"] = json!([long(1), long(2), long(3), long(4), long(5), long(6), "가방", "나".repeat(21), "바구니"]));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        // Refused once, with all of them written down as sent.
        for _ in ["looked for", "made"] {
            lock(&m).next.push(("marketplace/seller-products", 400, json!({ "code": "ERROR", "message": "안 돼요" })));
        }
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["ok"], false);
        b.sql(&format!("UPDATE listings SET sent = json_set(sent, '$.#tags', json('{}')) WHERE store_id = 2", json!([long(6), "나".repeat(21)])));
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["left_tags"], json!([long(6), "나".repeat(21)]));
        assert_eq!(lock(&m).body("external/v2/products")["originProduct"]["detailAttribute"]["seoInfo"]["sellerTags"].as_array().unwrap().len(), 9);
        let sent = |m: &Arc<Mutex<Market>>| lock(m).body("marketplace/seller-products")["items"][0]["searchTags"].clone();
        assert_eq!(sent(&m), json!([long(1), long(2), long(3), long(4), long(5), "가방", "바구니"]));
        // One that had no room goes when there is some, and one taken away at Coupang does not come back.
        lock(&m).coupang_product.as_mut().unwrap()["items"][0]["searchTags"].as_array_mut().unwrap().retain(|t| t != "바구니");
        rewrite(&b, id, |body| body["tags"].as_array_mut().unwrap().retain(|t| *t != json!(long(1))));
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["left_tags"], json!(["나".repeat(21)]));
        assert_eq!(sent(&m), json!([long(2), long(3), long(4), long(5), long(6), "가방"]));
        rewrite(&b, id, |body| body["tags"] = json!([long(7), "여행"]));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(sent(&m), json!([long(7), "여행"]));
        // What was written at Coupang is not dropped to make room.
        lock(&m).coupang_product.as_mut().unwrap()["items"][0]["searchTags"] = json!(["하나", long(8), long(9)]);
        rewrite(&b, id, |body| body["tags"] = json!([long(1), long(2), long(3), long(4), "끝"]));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(sent(&m), json!([long(1), long(2), long(3), "끝", "하나", long(8), long(9)]));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(sent(&m).as_array().unwrap().len(), 7, "sent again, it stays the same");
    }

    #[test]
    fn naver_asks_the_buyer_and_sells_more_beside_it() {
        let (b, m) = bench();
        let id = product(&b);
        let extra = |group: &str, name: &str, price: i64, stock: i64| json!({ "group": group, "name": name, "price": price, "stock": stock });
        rewrite(&b, id, |body| {
            body["texts"] = json!([" 각인 문구 ", "각인 문구", ""]);
            body["extras"] = json!([extra("", "손잡이", 2000, 5), extra("덮개", "큰 것", 3000, 7)]);
        });
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert!(!lock(&m).body("marketplace/seller-products").to_string().contains("손잡이"));
        let new = lock(&m).body("external/v2/products")["originProduct"]["detailAttribute"].clone();
        assert_eq!((&new["optionInfo"]["optionCustom"], new["optionInfo"]["optionCombinations"].as_array().unwrap().len()), (&json!([{ "groupName": "각인 문구", "usable": true }]), 2));
        let row = |group: &str, name: &str, price: i64, stock: i64| json!({ "groupName": group, "name": name, "price": price, "stockQuantity": stock, "usable": true });
        assert_eq!(new["supplementProductInfo"], json!({ "sortType": "CREATE", "supplementProducts": [row("추가상품", "손잡이", 2000, 5), row("덮개", "큰 것", 3000, 7)] }));

        // At the store they got numbers, some were sold, and the seller added one of each there.
        let with = |mut row: Value, id: i64| {
            row["id"] = json!(id);
            row
        };
        {
            let mut m = lock(&m);
            let d = &mut m.naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"];
            d["optionInfo"]["optionCustom"] = json!([{ "id": 1, "groupName": "각인 문구", "usable": true }, { "id": 2, "groupName": "선물 메모", "usable": true }]);
            d["supplementProductInfo"]["supplementProducts"] = json!([with(row("추가상품", "손잡이", 2000, 1), 1), with(row("덮개", "큰 것", 3000, 7), 2), with(row("덮개", "작은 것", 1000, 9), 3)]);
        }
        let live = lock(&m).naver_product.clone().unwrap()["originProduct"]["detailAttribute"].clone();
        rewrite(&b, id, |body| body["price"] = json!(17000));
        assert_eq!(resend(&b, &m, id).unwrap()["detailAttribute"], live);
        rewrite(&b, id, |body| {
            body["texts"] = json!(["차 번호"]);
            body["extras"] = json!([extra("", "손잡이", 2500, 5), extra("", "바퀴", 4000, 3)]);
        });
        let now = resend(&b, &m, id).unwrap()["detailAttribute"].clone();
        assert_eq!(now["optionInfo"]["optionCustom"], json!([{ "id": 2, "groupName": "선물 메모", "usable": true }, { "groupName": "차 번호", "usable": true }]));
        assert_eq!(now["supplementProductInfo"]["supplementProducts"], json!([with(row("추가상품", "손잡이", 2500, 1), 1), with(row("덮개", "작은 것", 1000, 9), 3), row("추가상품", "바퀴", 4000, 3)]));
        assert_eq!(now["optionInfo"]["optionCombinations"], live["optionInfo"]["optionCombinations"]);

        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"]["supplementProductInfo"]["supplementProducts"] = json!([]);
        rewrite(&b, id, |body| body["extras"][0]["stock"] = json!(1));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.extra_gone"));
        rewrite(&b, id, |body| body["extras"][1]["name"] = json!("손잡이"));
        assert_eq!(resend(&b, &m, id).unwrap_err(), user("error.need_extra"));
    }

    #[test]
    fn brought_again_it_gets_what_an_older_version_left_out() {
        let (b, m) = bench();
        let id = product(&b);
        let old = b.call("reg.get", json!({ "id": id }))["body"].clone();
        let listed = json!({ "store": 1, "market_no": "11", "shop_no": "22" });
        let id = b.call("reg.save", json!({ "name": "컵", "body": old, "listed": listed }))["id"].as_i64().unwrap();
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        lock(&m).naver_product = Some(json!({ "originProduct": { "name": "컵", "statusType": "SALE", "salePrice": 18900, "detailContent": "", "detailAttribute": {
            "naverShoppingSearchInfo": { "brandName": "초록" },
            "optionInfo": { "optionCustom": [{ "id": 1, "groupName": "각인", "usable": true }] },
            "supplementProductInfo": { "supplementProducts": [{ "id": 5, "groupName": "", "name": "끈", "price": 1000, "stockQuantity": 9, "usable": true }] },
        } }, "smartstoreChannelProduct": {} }));
        let mut read = old.clone();
        (read["brand"], read["texts"], read["extras"], read["price"]) = (json!("초록"), json!(["각인"]), json!([{ "group": "", "name": "끈", "price": 1000, "stock": 9 }]), json!(5));
        assert_eq!(b.call("reg.save", json!({ "name": "컵", "body": read, "listed": listed })), json!({ "id": id, "known": true }));
        let body = b.call("reg.get", json!({ "id": id }))["body"].clone();
        assert_eq!((&body["brand"], &body["texts"], &body["extras"], &body["price"]), (&read["brand"], &read["texts"], &read["extras"], &old["price"]));
        let live = lock(&m).naver_product.clone().unwrap()["originProduct"]["detailAttribute"]["supplementProductInfo"].clone();
        rewrite(&b, id, |body| body["extras"][0]["price"] = json!(1500));
        let mut want = live["supplementProducts"].clone();
        want[0]["price"] = json!(1500);
        let now = resend(&b, &m, id).unwrap()["detailAttribute"].clone();
        assert_eq!((&now["supplementProductInfo"]["supplementProducts"], &now["naverShoppingSearchInfo"]["brandName"]), (&want, &json!("초록")));
    }

    #[test]
    fn a_product_without_options_can_ask_the_buyer() {
        let (b, m) = bench();
        let id = product(&b);
        rewrite(&b, id, |body| {
            body["options"] = json!([]);
            body["stock"] = json!(4);
            body["texts"] = json!(["각인"]);
        });
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let new = lock(&m).body("external/v2/products")["originProduct"].clone();
        assert_eq!((&new["detailAttribute"]["optionInfo"], &new["stockQuantity"]), (&json!({ "useStockManagement": true, "optionCustom": [{ "groupName": "각인", "usable": true }] }), &json!(4)));
    }

    #[test]
    fn every_page_ends_with_the_sellers_own_pictures() {
        let (b, m) = bench();
        let id = product(&b);
        let picture = || b.call("photos.add", json!({ "data": PIXEL, "w": 1, "h": 1, "thumb": PIXEL }))["id"].clone();
        let (guide, page) = (picture(), picture());
        b.call("seller.save", json!({ "seller": { "notice": { "photos": [guide] } } }));
        b.sql("UPDATE photos SET made_at = 0");
        crate::photos::sweep(&b.app).unwrap();
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        let naver = |m: &Arc<Mutex<Market>>| lock(m).naver_product.as_ref().unwrap()["originProduct"]["detailContent"].as_str().unwrap().to_string();
        assert!(naver(&m).ends_with("<div style=\"text-align:center\"><img src=\"https://shop-phinf.pstatic.net/2.png\" style=\"display:block;max-width:100%;margin:0 auto\"></div>"), "{}", naver(&m));
        let coupang = |m: &Arc<Mutex<Market>>| lock(m).coupang_product.as_ref().unwrap()["items"][0]["contents"].clone();
        assert_eq!(coupang(&m)[0]["contentDetails"][0]["content"].as_str().unwrap().matches("<img ").count(), 2);

        b.sql("UPDATE photos SET made_at = strftime('%s','now')");
        let page = if b.call("photos.thumbs", json!({ "ids": [page] }))["photos"].as_array().unwrap().is_empty() { picture() } else { page };
        rewrite(&b, id, |body| body["page"] = json!({ "id": 1, "photos": [page] }));
        assert_eq!(b.call("reg.swap", json!({ "id": id, "store": 1 }))["ok"], true);
        assert_eq!(naver(&m).matches("<img ").count(), 2);
        b.call("reg.swap", json!({ "id": id, "store": 2 }));
        assert_eq!(coupang(&m).as_array().unwrap().iter().map(|c| c["contentsType"].as_str().unwrap()).collect::<Vec<_>>(), ["IMAGE_NO_SPACE", "IMAGE_NO_SPACE"]);

        // At Naver's own place for pictures, and at addresses the seller gave.
        for (at, first) in [("naver", "https://shop-phinf.pstatic.net/"), ("paste", "https://a.com/")] {
            place(&b, at);
            b.call("photos.paste", json!({ "addresses": { page.to_string(): "https://a.com/1.jpg", guide.to_string(): "https://a.com/2.jpg" } }));
            assert_eq!(b.call("reg.swap", json!({ "id": id, "store": 2 }))["ok"], true);
            assert!(coupang(&m).as_array().unwrap().iter().all(|c| c["contentDetails"][0]["content"].as_str().unwrap().starts_with(first)), "{}", coupang(&m));
            assert_eq!(coupang(&m).as_array().unwrap().len(), 2);
        }
        place(&b, "ftp");

        // A page that came from the store stays as it is.
        rewrite(&b, id, |body| {
            body["page"] = json!({ "id": 0, "photos": [] });
            body["html"] = json!("<p>쓰던 글</p>");
        });
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(coupang(&m)[0]["contentDetails"][0]["content"], "<p>쓰던 글</p>");
    }

    #[test]
    fn a_certificate_is_never_left_out_quietly() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).next.push(("v1/categories/500", 500, json!({})));
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 1 }))["ok"], false);
        assert_eq!((state(&b, id, 1)["state"].clone(), lock(&m).count("POST external/v2/products")), (json!("bad"), 0));
        lock(&m).certs = json!([{ "certificationType": "KC_CHILD", "name": "어린이제품", "dataType": "CODE" }]);
        let cert = |answer: Value| {
            rewrite(&b, id, |body| body["certs"] = answer);
            b.call("reg.send", json!({ "id": id, "store": 2 }));
            lock(&m).body("marketplace/seller-products")["items"][0]["certifications"][0]["certificationType"].clone()
        };
        assert_eq!(cert(json!({ "coupang": { "kind": "KC_CHILD", "code": "WRONG" } })), "KC_CHILD");
        assert_eq!(cert(json!({})), "KC_CHILD", "not answered here");
        assert_eq!(cert(json!({ "coupang": { "kind": "none" } })), "NOT_REQUIRED");
    }

    #[test]
    fn reads_coupang_as_its_documents_write() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).next.push(("/seller-products", 200, json!({ "code": "ERROR", "message": "[]. 유효하지 않은 구매 옵션이 있어요.", "data": null, "details": "길게", "errorItems": [{ "itemAttributes": [{ "attributeTypeName": "총 수량", "message": "필수예요." }] }, { "itemAttributes": [{ "attributeTypeName": "총 수량", "message": "필수예요." }] }] })));
        lock(&m).next.insert(0, ("external-vendor-sku-codes", 400, json!({ "code": "ERROR", "message": "not found" })));
        let r = b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!((&r["trouble"]["code"], &r["trouble"]["words"]), (&json!("refused"), &json!("유효하지 않은 구매 옵션이 있어요. 총 수량: 필수예요.")));
        lock(&m).next.push(("external-vendor-sku-codes", 400, json!({ "code": "ERROR", "message": "not found" })));
        lock(&m).next.push(("/seller-products", 200, json!({ "code": "200", "message": "", "data": { "code": "SUCCESS", "message": "", "data": 33 } })));
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["state"], "wait");
        lock(&m).coupang_product = Some(json!({ "items": [] }));
        let brand = || {
            b.call("reg.send", json!({ "id": id, "store": 2 }));
            lock(&m).body("marketplace/seller-products")["brand"].clone()
        };
        assert_eq!(brand(), "GENERIC");
        lock(&m).coupang_product.as_mut().unwrap()["brand"] = json!("모모");
        assert_eq!(brand(), "모모");
    }

    #[test]
    fn reads_the_numbers_an_older_version_kept() {
        let old: crate::reg::Numbers = serde_json::from_str(r#"{"":[18900,0],"그레이":[1000,3]}"#).unwrap();
        assert_eq!((old.price(""), old.stock("그레이"), old.tags.len()), (Some(18900), Some(3), 0));
        assert_eq!(serde_json::to_value(&old).unwrap(), json!({ "": [18900, 0], "그레이": [1000, 3] }));
    }

    #[test]
    fn brings_every_form_of_naver_options() {
        let (b, m) = bench();
        let bring = |info: Value, more: Value| {
            let mut detail = json!({ "optionInfo": info });
            detail.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            lock(&m).naver_product = Some(json!({ "originProduct": { "name": "티셔츠", "salePrice": 10000, "stockQuantity": 40, "detailAttribute": detail } }));
            b.call("reg.naver_item", json!({ "store": 1, "no": "11" }))
        };
        let two = bring(
            json!({ "optionCombinationGroupNames": { "optionGroupName1": "색상", "optionGroupName2": "사이즈" }, "optionCombinations": [{ "optionName1": "화이트", "optionName2": "S", "price": 500, "stockQuantity": 3, "usable": true }], "optionCustom": [{ "groupName": "각인", "usable": true }] }),
            json!({ "naverShoppingSearchInfo": { "brandName": "초록창고" }, "supplementProductInfo": { "supplementProducts": [{ "name": "끈", "usable": true }, { "name": "안 파는 끈", "usable": false }] }, "seoInfo": { "sellerTags": [{ "text": "반팔" }] } }),
        );
        assert_eq!((&two["option_name"], &two["option_name2"]), (&json!("색상"), &json!("사이즈")));
        assert_eq!(two["options"], json!([{ "name": "화이트", "name2": "S", "extra": 500, "stock": 3 }]));
        assert_eq!((&two["left_out"], &two["tags"]), (&json!(["extra", "text"]), &json!(["반팔"])));
        assert_eq!((&two["texts"], &two["extras"], &two["brand"]), (&json!(["각인"]), &json!([{ "group": "", "name": "끈", "price": 0, "stock": 0 }]), &json!("초록창고")));
        let simple = bring(json!({ "optionSimple": [{ "groupName": "색상", "name": "화이트", "usable": true }, { "groupName": "색상", "name": "블랙", "usable": true }, { "groupName": "사이즈", "name": "S", "usable": true }, { "groupName": "사이즈", "name": "L", "usable": true }] }), json!({}));
        assert_eq!((simple["options"].as_array().unwrap().len(), &simple["options"][1], &simple["left_out"]), (4, &json!({ "name": "화이트", "name2": "L", "extra": 0, "stock": 40 }), &json!(["stock"])));
        let standard = bring(json!({ "standardOptionGroups": [{ "groupName": "색상" }], "optionStandards": [{ "optionName1": "화이트", "stockQuantity": 6, "usable": true }] }), json!({}));
        assert_eq!((&standard["option_name"], &standard["options"]), (&json!("색상"), &json!([{ "name": "화이트", "name2": "", "extra": 0, "stock": 6 }])));
    }

    #[test]
    fn naver_wants_an_option_at_the_plain_price() {
        let (b, m) = bench();
        let id = product(&b);
        rewrite(&b, id, |body| body["options"][0]["stock"] = json!(0));
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.need_base_option"));
        rewrite(&b, id, |body| body["options"][1]["name"] = json!("베이지"));
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 2 })).unwrap_err(), user("error.need_option"));
        assert!(lock(&m).sent.is_empty());
    }

    #[test]
    fn asks_for_certificates_and_sends_them() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).category = json!({ "id": "500", "exceptionalCategories": ["KC_CERTIFICATION", "CHILD_CERTIFICATION"], "certificationInfos": [{ "id": 1, "name": "어린이제품 안전인증", "kindTypes": ["CHILD_CERTIFICATION"] }] });
        lock(&m).certs = json!([{ "certificationType": "NOT_REQUIRED", "name": "인증대상아님", "dataType": "NONE" }, { "certificationType": "KC_CHILD", "name": "어린이제품", "dataType": "CODE", "required": "MANDATORY" }]);
        let certs = b.call("reg.asks", json!({ "id": id, "store": 1 }))["certs"].clone();
        assert_eq!((&certs[0]["known"], &certs[1]["known"][0]["id"]), (&json!([]), &json!("1")));
        let kc = b.call("reg.asks", json!({ "id": id, "store": 2 }))["certs"].clone();
        assert_eq!(kc, json!([{ "kind": "coupang", "must": true, "known": [{ "id": "KC_CHILD", "name": "어린이제품", "code": true }] }]));
        for store in [1, 2] {
            assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": store })).unwrap_err(), user("error.need_cert"));
        }
        rewrite(&b, id, |body| body["certs"] = json!({ "KC_CERTIFICATION": { "kind": "none" }, "CHILD_CERTIFICATION": { "kind": "1", "code": " CB1 " }, "coupang": { "kind": "KC_CHILD", "code": "CB1" } }));
        for store in [1, 2] {
            assert_eq!(b.call("reg.send", json!({ "id": id, "store": store }))["ok"], true);
        }
        let detail = lock(&m).body("external/v2/products")["originProduct"]["detailAttribute"].clone();
        assert_eq!(detail["certificationTargetExcludeContent"], json!({ "kcCertifiedProductExclusionYn": "TRUE", "childCertifiedProductExclusionYn": false }));
        assert_eq!(detail["productCertificationInfos"], json!([{ "certificationInfoId": 1, "certificationKindType": "CHILD_CERTIFICATION", "certificationNumber": "CB1" }]));
        assert_eq!(detail["naverShoppingSearchInfo"]["modelName"], "캔버스 빨래 바구니");
        assert_eq!(lock(&m).body("marketplace/seller-products")["items"][0]["certifications"], json!([{ "certificationType": "KC_CHILD", "certificationCode": "CB1" }]));
    }

    #[test]
    fn a_lost_answer_does_not_make_a_second_product() {
        for (store, path) in [(1, "POST external/v2/products"), (2, "POST v2/providers/seller_api/apis/api/v1/marketplace/seller-products")] {
            let (b, m) = bench();
            let id = product(&b);
            if store == 2 {
                lock(&m).next.push(("external-vendor-sku-codes", 400, json!({ "code": "ERROR", "message": "not found" })));
            }
            lock(&m).next.push((if store == 1 { "/v2/products" } else { "/seller-products" }, 0, Value::Null));
            assert_eq!(b.call("reg.send", json!({ "id": id, "store": store }))["trouble"]["code"], "offline");
            let of = |b: &Bench| b.call("reg.get", json!({ "id": id }))["listings"][0]["state"].clone();
            assert_eq!(of(&b), "unsure");
            assert_eq!(b.call("reg.send", json!({ "id": id, "store": store }))["ok"], true);
            assert_eq!(lock(&m).count(path), 0, "found, not made again");
            assert_ne!(of(&b), "unsure");
        }
    }

    #[test]
    fn an_answer_missing_before_it_left_can_be_sent_again() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).next.push(("/v2/products", 503, json!({})));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        assert_eq!(state(&b, id, 1)["state"], "unsure");
        // It may only be slow to turn up: nothing is made again right away.
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.just_sent"));
        assert_eq!(state(&b, id, 1)["state"], "unsure");
        b.sql("UPDATE listings SET sent_at = sent_at - 200");
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 1 }))["state"], "ok");
        assert_eq!(lock(&m).count("POST external/v2/products"), 1);
    }

    #[test]
    fn two_windows_cannot_send_the_same_product() {
        let (b, _) = bench();
        let id = product(&b);
        b.sql(&format!("INSERT INTO listings (product_id, store_id, state, sent_at) VALUES ({id}, 1, 'sending', {})", chrono::Utc::now().timestamp()));
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.sending"));
        b.sql("UPDATE listings SET sent_at = 0");
        follow(&b.app).unwrap();
        assert_eq!(state(&b, id, 1)["state"], "unsure");
    }

    #[test]
    fn says_what_is_missing_and_leaves_no_trace() {
        let (b, m) = bench();
        let id = b.call("reg.save", json!({ "name": "빈 상품", "body": {} }))["id"].clone();
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.need_price"));
        assert!(b.call("reg.get", json!({ "id": id }))["listings"].as_array().unwrap().is_empty());
        assert!(lock(&m).sent.is_empty());
    }

    #[test]
    fn a_refusal_is_kept_with_its_words() {
        let (b, m) = bench();
        let id = product(&b);
        lock(&m).next.push(("/v2/products", 400, json!({ "code": "BadRequest", "message": "x", "invalidInputs": [{ "message": "카테고리를 확인해 주세요" }] })));
        let r = b.call("reg.send", json!({ "id": id, "store": 1 }));
        assert_eq!((&r["trouble"]["code"], &r["trouble"]["words"]), (&json!("refused"), &json!("카테고리를 확인해 주세요")));
        assert_eq!((&state(&b, id, 1)["state"], &state(&b, id, 1)["words"]), (&json!("bad"), &json!("카테고리를 확인해 주세요")));
    }

    #[test]
    fn sending_again_changes_what_is_there() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["customerBenefit"] = json!({ "immediateDiscountPolicy": { "discountMethod": { "value": 900, "unitType": "WON" } } });
        lock(&m).naver_product.as_mut().unwrap()["originProduct"]["detailAttribute"]["optionInfo"]["optionCombinations"][0]["id"] = json!(9001);
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["price"] = json!(17000);
        b.call("reg.save", p);
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 1 }))["state"], "ok");
        let o = lock(&m).body("origin-products/11")["originProduct"].clone();
        assert_eq!((&o["salePrice"], &o["customerBenefit"]["immediateDiscountPolicy"]["discountMethod"]["value"]), (&json!(17900), &json!(900)));
        let rows = &o["detailAttribute"]["optionInfo"]["optionCombinations"];
        assert_eq!((&rows[0]["id"], rows[1].get("id")), (&json!(9001), None));
        assert_eq!(lock(&m).count("POST external/v2/products"), 1);
    }

    #[test]
    fn follows_what_coupang_decides() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        let look = |status| {
            lock(&m).status = status;
            b.sql("UPDATE listings SET checked_at = 0");
            follow(&b.app).unwrap();
            state(&b, id, 1)
        };
        assert_eq!(look("승인요청")["state"], "wait");
        assert_eq!(look("승인반려")["words"], "대표 사진에 글자가 있어요");
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["state"], "wait");
        let again = lock(&m).body("marketplace/seller-products");
        assert_eq!((&again["sellerProductId"], &again["items"][1]["sellerProductItemId"]), (&json!(33), &json!(501)));
        let l = look("승인완료");
        assert_eq!((&l["state"], &l["shop_no"]), (&json!("ok"), &json!("44")));
        assert_eq!(lock(&b.notices).iter().map(|n| n["key"].clone()).collect::<Vec<_>>(), ["notice.returned", "notice.approved"]);
        const ITEM: &str = "PUT v2/providers/seller_api/apis/api/v1/marketplace/vendor-items/";
        let set = || lock(&m).sent.iter().filter_map(|s| s.0.strip_prefix(ITEM).map(String::from)).collect::<Vec<_>>();
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert!(set().is_empty(), "nothing was changed here, so what sold there stays counted");

        // The first option goes: the second keeps its own number, price and count.
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["options"] = json!([{ "name": "그레이", "extra": 2000, "stock": 3 }, { "name": "카키", "extra": 0, "stock": 9 }, { "name": "네이비", "extra": 0, "stock": 9 }]);
        b.call("reg.save", p);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(set(), ["701/prices/22000"]);
        let items = lock(&m).body("marketplace/seller-products")["items"].clone();
        let codes: Vec<_> = items.as_array().unwrap().iter().map(|i| i["externalVendorSku"].as_str().unwrap().rsplit('-').next().unwrap().to_string()).collect();
        assert_eq!((items[0]["vendorItemId"].clone(), items[1].get("vendorItemId"), codes), (json!(701), None, vec!["1".into(), "3".into(), "2".into()]));
    }

    #[test]
    fn a_renamed_option_stays_the_same_item() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        lock(&m).status = "승인완료";
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["options"][0]["name"] = json!("아이보리");
        b.call("reg.save", p);
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        assert_eq!(lock(&m).body("marketplace/seller-products")["items"][0]["vendorItemId"], 700);
        assert_eq!(lock(&m).sent.iter().filter(|s| s.0.contains("vendor-items")).count(), 0);
    }

    #[test]
    fn what_sold_at_naver_is_not_undone() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        {
            let mut m = lock(&m);
            let o = &mut m.naver_product.as_mut().unwrap()["originProduct"];
            o["salePrice"] = json!(15000);
            for (n, left) in [(0, 1), (1, 2)] {
                o["detailAttribute"]["optionInfo"]["optionCombinations"][n]["id"] = json!(9001 + n);
                o["detailAttribute"]["optionInfo"]["optionCombinations"][n]["stockQuantity"] = json!(left);
            }
        }
        let mut p = b.call("reg.get", json!({ "id": id }));
        p["body"]["desc"] = json!("글만 고쳤어요");
        p["body"]["options"][1]["stock"] = json!(7);
        b.call("reg.save", p);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let o = lock(&m).body("origin-products/11")["originProduct"].clone();
        let left: Vec<_> = o["detailAttribute"]["optionInfo"]["optionCombinations"].as_array().unwrap().iter().map(|r| r["stockQuantity"].clone()).collect();
        assert_eq!((&o["salePrice"], &o["stockQuantity"], left), (&json!(15000), &json!(8), vec![json!(1), json!(7)]));
    }

    #[test]
    fn a_buyer_pays_what_the_seller_wrote_also_with_a_discount() {
        use crate::reg::list::{price_for, price_now};
        let with = |unit: &str, value: i64, price: i64| json!({ "salePrice": price, "customerBenefit": { "immediateDiscountPolicy": { "discountMethod": { "unitType": unit, "value": value } } } });
        for (unit, value) in [("PERCENT", 10), ("PERCENT", 33), ("PERCENT", 7), ("WON", 900)] {
            let price = price_for(&with(unit, value, 10000), 18000);
            assert!((price_now(&with(unit, value, price)) - 18000).abs() <= 7, "{unit} {value}: {price}");
        }
        assert_eq!((price_for(&with("PERCENT", 10, 10000), 18000), price_for(&json!({}), 18000)), (20000, 18000));
    }

    #[test]
    fn a_store_connected_again_brings_nothing_twice() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        lock(&m).orders = vec![naver_order("N1", "이서현", "컵", "PURCHASE_DECIDED")];
        b.call("sell.collect", json!({}));
        let goods = b.call("sell.orders", json!({}))["goods"][0]["id"].clone();
        b.call("sell.goods_save", json!({ "id": goods, "supplier": "머그상사", "cost": 4000, "ship_cost": 0 }));
        b.call("stores.remove", json!({ "id": 1 }));
        // Another application of the same store: the marketplace's own numbers are the same.
        let mut other = naver_args();
        other["keys"]["id"] = json!("anotherapplication");
        assert_eq!(b.call("stores.connect", other)["ok"], true);
        b.call("sell.collect", json!({}));
        let p = b.call("sell.profit", json!({}));
        let naver = p["stores"].as_array().unwrap().iter().find(|s| s["market"] == "naver").unwrap();
        assert_eq!((&naver["sales"], &naver["goods"], &naver["unknown"]), (&json!(10000), &json!(4000), &json!(0)));
    }

    #[test]
    fn a_product_made_before_is_found_before_another_is_made() {
        let (b, m) = bench();
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.sql("DELETE FROM listings");
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        assert_eq!(lock(&m).count("POST external/v2/products"), 1);
        // An answer in words nobody can read may still mean it was made.
        lock(&m).naver_product = None;
        b.sql("DELETE FROM listings");
        lock(&m).next.push(("/v2/products", 200, Value::Null));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        assert_eq!(state(&b, id, 1)["state"], "unsure");
    }

    #[test]
    fn swaps_only_the_detail_page() {
        let (b, m) = bench();
        let id = product(&b);
        assert_eq!(b.app.call("reg.swap", &json!({ "id": id, "store": 1 })).unwrap_err(), user("error.need_page"));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        b.call("reg.send", json!({ "id": id, "store": 2 }));
        let before = lock(&m).naver_product.clone().unwrap();
        let mut p = b.call("reg.get", json!({ "id": id }));
        let page = b.call("photos.add", json!({ "data": PIXEL, "w": 1, "h": 1, "thumb": PIXEL }))["id"].clone();
        p["body"]["page"] = json!({ "id": 1, "photos": [page] });
        p["name"] = json!("바뀐 이름");
        b.call("reg.save", p);
        assert_eq!(b.call("reg.swap", json!({ "id": id, "store": 1 }))["ok"], true);
        let mut after = lock(&m).naver_product.clone().unwrap();
        assert_ne!(after, before);
        after["originProduct"]["detailContent"] = before["originProduct"]["detailContent"].clone();
        assert_eq!(after, before);
        assert_eq!(b.call("reg.swap", json!({ "id": id, "store": 2 }))["state"], "wait");
        assert_eq!(lock(&m).coupang_product.as_ref().unwrap()["items"][0]["contents"][0]["contentsType"], "IMAGE_NO_SPACE");
        assert!(b.call("reg.live", json!({ "id": id, "store": 2 }))["html"].as_str().unwrap().starts_with("<img src=\"https://img.shop.example/goods/"));
    }

    fn naver_order(id: &str, name: &str, goods: &str, status: &str) -> Value {
        json!({
            "order": { "orderId": format!("O{id}"), "paymentDate": chrono::Utc::now().to_rfc3339() },
            "productOrder": { "productOrderId": id, "productOrderStatus": status, "placeOrderStatus": "NOT_YET", "productId": goods, "productName": goods, "quantity": 1, "totalPaymentAmount": 10000, "deliveryFeeAmount": 3000,
                "paymentCommission": 300, "saleCommission": 200, "shippingAddress": { "name": name, "tel1": "010-1", "baseAddress": "경기", "detailedAddress": "1호", "zipCode": "1" } },
        })
    }

    fn sheet(status: &str, cancel: i64) -> Value {
        json!({ "shipmentBoxId": 900, "orderId": 800, "status": status, "paidAt": chrono::Utc::now().to_rfc3339(), "receiver": { "name": "정하늘", "safeNumber": "050-1", "addr1": "부산", "addr2": "", "postCode": "4" }, "shippingPrice": { "units": 2500, "nanos": 0 },
            "orderItems": [{ "vendorItemId": 700, "sellerProductId": 33, "sellerProductName": "매트", "sellerProductItemName": "그레이", "shippingCount": 2, "cancelCount": cancel, "orderPrice": { "units": 40000 }, "discountPrice": { "units": 3000 }, "coupangDiscount": { "units": 1000 } }] })
    }

    fn orders(b: &Bench) -> Vec<Value> {
        let mut v = b.call("sell.orders", json!({}))["orders"].as_array().unwrap().clone();
        v.sort_by_key(|o| o["id"].as_i64());
        v
    }

    #[test]
    fn sends_what_the_seller_saw() {
        let (b, m) = bench();
        let id = product(&b);
        let shown = b.call("reg.get", json!({ "id": id }));
        let mut later = shown["body"].clone();
        later["price"] = json!(2);
        later["cprice"] = json!(2);
        b.call("reg.save", json!({ "id": id, "name": "쓰다 만 이름", "body": later }));
        b.call("reg.send", json!({ "id": id, "store": 2, "name": shown["name"], "body": shown["body"] }));
        let c = lock(&m).body("marketplace/seller-products");
        assert_eq!((&c["sellerProductName"], &c["items"][0]["salePrice"]), (&shown["name"], &json!(20000)));
        assert_eq!(b.call("reg.get", json!({ "id": id }))["body"]["price"], 2, "what is written meanwhile stays");
    }

    #[test]
    fn a_page_outlives_its_product() {
        let (b, _) = bench();
        let id = product(&b);
        let page = b.call("page.save", json!({ "name": "가", "kind": "page", "product": id, "body": {} }));
        assert_eq!(page["product"], id);
        b.call("reg.remove", json!({ "id": id }));
        let again = b.call("page.save", json!({ "id": page["id"], "name": "나", "kind": "page", "product": id, "body": {} }));
        assert_eq!((&again["id"], &again["product"]), (&page["id"], &Value::Null));
    }

    #[test]
    fn a_line_given_back_names_its_courier() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("N1", "박민수", "컵", "PAYED"), naver_order("N2", "이서현", "컵", "PAYED")];
        b.call("sell.collect", json!({}));
        let read = b.call("sell.numbers_read", json!({ "text": "한진택배\n박민수 512088417702\n이서훈 512088417703", "carrier": "CJGLS" }));
        assert_eq!(read["lost"][0]["line"], "한진택배 이서훈 512088417703");
        b.call("sell.numbers_read", json!({ "text": "한진택배 이서현 512088417703", "carrier": "CJGLS" }));
        let parcels = b.call("sell.orders", json!({}))["parcels"].clone();
        assert!(parcels.as_array().unwrap().iter().all(|p| p["numbers"][0]["carrier"] == "HANJIN"), "{parcels}");
    }

    #[test]
    fn an_order_from_its_arrival_to_its_tracking_number() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("N1", "이서현", "컵", "PAYED"), naver_order("N2", "이서현", "타월", "PAYED"), naver_order("N3", "박민수", "컵", "CANCELED")];
        lock(&m).sheets = vec![sheet("ACCEPT", 0)];
        b.call("sell.collect", json!({}));
        let seen = orders(&b);
        assert_eq!(seen.iter().map(|o| (o["state"].as_str().unwrap(), o["receiver"].as_str().unwrap(), o["amount"].as_i64().unwrap())).collect::<Vec<_>>(), [("new", "이*현", 10000), ("new", "이*현", 10000), ("new", "정*늘", 38000)]);
        assert!(!b.call("sell.orders", json!({})).to_string().contains("이서현"));

        let ids: Vec<_> = seen.iter().map(|o| o["id"].clone()).collect();
        assert!(b.call("sell.slip", json!({ "ids": ids, "text": true }))["text"].as_str().unwrap().contains("이서현"));
        assert_eq!(b.call("sell.confirm", json!({ "ids": ids }))["left"], 0);
        assert_eq!(lock(&m).count("PATCH v2/providers/openapi/apis/api/v4/vendors/A00012345/ordersheets/acknowledgement"), 1);
        assert!(orders(&b).iter().all(|o| o["state"] == "wait"));

        // One number covers both things of one buyer. An unknown name is given back.
        let read = b.call("sell.numbers_read", json!({ "text": "이서현 CJ대한통운 6401-2233-0917\n정하늘 한진 512088417702\n홍길동 한진 512088417703" }));
        assert_eq!((&read["found"], &read["lost"][0]["tracking"]), (&json!(3), &json!("512088417703")));
        let plan = b.call("sell.orders", json!({}))["parcels"].clone();
        assert!(plan.as_array().unwrap().iter().all(|p| p["state"] == "ready"), "{plan}");
        let sent = b.call("sell.send", json!({ "ids": ids }));
        assert_eq!((&sent["sent"], &sent["failed"]), (&json!(2), &json!(1)));
        assert_eq!(orders(&b).iter().map(|o| o["state"].as_str().unwrap()).collect::<Vec<_>>(), ["sent", "wait", "sent"]);
        assert_eq!(b.call("sell.orders", json!({}))["parcels"][0]["words"], "이미 취소된 주문이에요");
        let c = lock(&m).body("orders/invoices");
        assert_eq!(c["orderSheetInvoiceApplyDtos"][0], json!({ "shipmentBoxId": 900, "orderId": 800, "vendorItemId": 700, "deliveryCompanyCode": "HANJIN", "invoiceNumber": "512088417702", "splitShipping": false, "preSplitShipped": false, "estimatedShippingDate": "" }));

        // The marketplace still tells the old state: a sent order does not come back.
        b.call("sell.collect", json!({}));
        assert_eq!(orders(&b)[0]["state"], "sent");
    }

    #[test]
    fn what_a_buyer_wrote_does_not_make_another_product() {
        let (b, m) = bench();
        let order = |id: &str, option: &str| {
            let mut o = naver_order(id, "이서현", "컵", "PAYED");
            o["productOrder"]["productOption"] = json!(option);
            o
        };
        let costs = |b: &Bench| {
            let mut v: Vec<_> = b.call("sell.orders", json!({}))["goods"].as_array().unwrap().iter().map(|g| (g["option"].as_str().unwrap().to_string(), g["cost"].as_i64())).collect();
            v.sort();
            v
        };
        let is = |rows: &[(&str, Option<i64>)]| rows.iter().map(|r| (r.0.to_string(), r.1)).collect::<Vec<_>>();
        // Naver does not say what it asks: each is kept as it is written.
        lock(&m).orders = vec![order("N1", "색상: 빨강 / 각인: 우리집")];
        b.call("sell.collect", json!({}));
        assert_eq!(costs(&b), is(&[("색상: 빨강 / 각인: 우리집", None)]));
        b.sql("UPDATE goods SET cost = 4000");
        b.sql("UPDATE asked SET read_at = 0");

        lock(&m).asks = json!({ "optionCombinationGroupNames": { "optionGroupName1": "색상" }, "optionCombinations": [], "optionCustom": [{ "groupName": "각인", "usable": true }] });
        let mut beside = order("N5", "");
        beside["productOrder"]["productClass"] = json!("추가구성상품");
        beside["productOrder"]["productName"] = json!("받침");
        lock(&m).orders = vec![order("N1", "색상: 빨강 / 각인: 우리집"), order("N2", "색상: 빨강 / 각인: 3/4 크기"), order("N3", "각인: a / b / 색상: 파랑"), order("N4", "각인: 하나"), beside];
        b.call("sell.collect", json!({}));
        assert_eq!(costs(&b), is(&[("", None), ("받침", None), ("색상: 빨강", Some(4000)), ("색상: 파랑", None)]));
        assert!(orders(&b).iter().any(|o| o["option"] == "색상: 빨강 / 각인: 3/4 크기"), "the seller still reads what was written");
    }

    #[test]
    fn orders_come_together_once_we_know_what_was_asked() {
        let (b, m) = bench();
        let order = |id: &str, option: &str| {
            let mut o = naver_order(id, "이서현", "22", "PAYED");
            o["productOrder"]["productOption"] = json!(option);
            o
        };
        let goods = |b: &Bench| b.call("sell.orders", json!({}))["goods"].as_array().unwrap().iter().map(|g| (g["option"].as_str().unwrap().to_string(), g["cost"].as_i64())).collect::<Vec<_>>();
        let asked = |m: &Arc<Mutex<Market>>| lock(m).asked;
        let id = product(&b);
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        let names = json!({ "optionGroupName1": "색상" });
        lock(&m).asks = json!({ "optionCombinationGroupNames": names });
        lock(&m).orders = vec![order("N1", "색상: 빨강")];
        b.call("sell.collect", json!({}));
        b.sql("UPDATE goods SET cost = 4000");
        b.call("sell.collect", json!({}));
        assert_eq!(asked(&m), 1, "titles we know are not asked again");

        // The seller adds a line to write in, and Naver is too busy to tell.
        rewrite(&b, id, |body| body["texts"] = json!(["각인"]));
        resend(&b, &m, id).unwrap();
        lock(&m).asks = json!({ "optionCombinationGroupNames": names, "optionCustom": [{ "groupName": "각인" }] });
        lock(&m).orders = vec![order("N1", "색상: 빨강"), order("N2", "색상: 빨강 / 각인: 하나"), order("N3", "색상: 빨강 / 각인: 둘")];
        lock(&m).next.push(("channel-products/22", 429, json!({})));
        lock(&m).next.push(("channel-products/22", 429, json!({})));
        lock(&m).next.push(("channel-products/22", 429, json!({})));
        lock(&m).next.push(("channel-products/22", 429, json!({})));
        b.call("sell.collect", json!({}));
        assert_eq!(goods(&b).len(), 3);
        b.sql("UPDATE goods SET supplier = '창고' WHERE option LIKE '%하나'");
        b.sql("UPDATE goods SET cost = 4500, ship_cost = 700 WHERE option LIKE '%둘'");
        lock(&m).next.clear();
        b.call("sell.collect", json!({}));
        assert_eq!(goods(&b), [("색상: 빨강".to_string(), Some(4500))]);
        let kept = b.call("sell.orders", json!({}))["goods"][0].clone();
        assert_eq!((&kept["supplier"], &kept["ship_cost"]), (&json!("창고"), &json!(700)), "nothing the seller wrote is lost: {kept}");
        let of: std::collections::HashSet<_> = orders(&b).iter().map(|o| o["goods"].to_string()).collect();
        assert_eq!((orders(&b).len(), of.len()), (3, 1), "{of:?}");
    }

    #[test]
    fn a_cost_the_seller_wrote_wins_over_the_one_it_came_with() {
        let (b, m) = bench();
        let order = |id: &str, option: &str| {
            let mut o = naver_order(id, "이서현", "22", "PAYED");
            o["productOrder"]["productOption"] = json!(option);
            o
        };
        let id = product(&b);
        rewrite(&b, id, |body| body["cost"] = json!({ "goods": 3000, "ship": 500 }));
        b.call("reg.send", json!({ "id": id, "store": 1 }));
        lock(&m).orders = vec![order("N1", "각인: 하나"), order("N2", "각인: 둘")];
        b.call("sell.collect", json!({}));
        b.sql("UPDATE goods SET cost = 3300 WHERE option = '각인: 하나'");
        b.sql("UPDATE asked SET read_at = 0");
        lock(&m).asks = json!({ "optionCustom": [{ "groupName": "각인" }] });
        b.call("sell.collect", json!({}));
        let goods = b.call("sell.orders", json!({}))["goods"].clone();
        assert_eq!((goods.as_array().unwrap().len(), &goods[0]["cost"], &goods[0]["ship_cost"]), (1, &json!(3300), &json!(500)), "{goods}");
    }

    #[test]
    fn what_is_sold_beside_a_product_leaves_its_cost() {
        let (b, m) = bench();
        let mut o = naver_order("N1", "이서현", "22", "PAYED");
        lock(&m).orders = vec![o.clone()];
        b.call("sell.collect", json!({}));
        b.sql("UPDATE goods SET cost = 4000");
        o["productOrder"]["productClass"] = json!("추가구성상품");
        o["productOrder"]["productName"] = json!("받침");
        lock(&m).orders = vec![o];
        b.call("sell.collect", json!({}));
        let v = b.call("sell.orders", json!({}));
        let of = v["goods"].as_array().unwrap().iter().find(|g| g["id"] == v["orders"][0]["goods"]).unwrap();
        assert_eq!((&of["option"], &of["cost"]), (&json!("받침"), &Value::Null));
        assert_eq!(b.call("sell.profit", json!({}))["items"][0]["name"], "받침");
    }

    #[test]
    fn an_order_canceled_at_coupang_leaves_the_list() {
        let (b, m) = bench();
        lock(&m).sheets = vec![sheet("INSTRUCT", 0)];
        b.call("sell.collect", json!({}));
        lock(&m).sheets.clear();
        lock(&m).next.push(("ordersheets/900", 500, json!({})));
        b.call("sell.collect", json!({}));
        assert_eq!(orders(&b).len(), 1, "no answer changes nothing");
        lock(&m).next.push(("ordersheets/900", 400, json!({ "code": 400, "message": "해당 주문이 취소 또는 반품되었습니다." })));
        b.call("sell.collect", json!({}));
        assert!(orders(&b).is_empty());
    }

    #[test]
    fn a_store_that_cannot_be_read_is_said_so() {
        let (b, _) = bench();
        b.call("sell.collect", json!({}));
        assert!(b.call("sell.orders", json!({}))["trouble"].is_null());
        b.sql("UPDATE settings SET value = '5' WHERE key = 'orders.2.at'");
        b.sql("UPDATE stores SET state = 'ip' WHERE id = 2");
        b.call("sell.collect", json!({}));
        let v = b.call("sell.orders", json!({}));
        assert_eq!((&v["trouble"], &v["read_at"]), (&json!({ "store": 2, "trouble": { "code": "ip", "words": "" } }), &json!(5)));
    }

    #[test]
    fn a_repeated_file_does_not_ship_the_next_order() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("1001", "이서현", "컵", "PAYED")];
        b.call("sell.collect", json!({}));
        b.sql("UPDATE orders SET state = 'sent', tracking = '640122330917'");
        lock(&m).orders = vec![naver_order("1002", "이서현", "타월", "PAYED"), naver_order("1003", "박민수", "컵", "EXCHANGED")];
        b.call("sell.collect", json!({}));
        let r = b.call("sell.numbers_read", json!({ "text": "이서현 CJ 640122330917" }));
        assert_eq!(r, json!({ "found": 0, "lost": [], "before": 1 }));
        assert_eq!(b.call("sell.numbers_read", json!({ "text": "이서현 CJ 640122330999" }))["found"], 1);
        assert_eq!(orders(&b).iter().map(|o| o["state"].as_str().unwrap()).collect::<Vec<_>>(), ["sent", "new", "done"]);
    }

    #[test]
    fn half_a_bundle_and_two_numbers_wait_for_the_seller() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("N1", "이서현", "컵", "PAYED"), naver_order("N2", "이서현", "타월", "PAYED")];
        b.call("sell.collect", json!({}));
        let id = orders(&b)[0]["id"].clone();
        b.call("sell.number_put", json!({ "order": id, "carrier": "CJGLS", "tracking": "640122330917" }));
        let plan = || b.call("sell.orders", json!({}))["parcels"].clone();
        assert_eq!(plan()[0]["state"], "wait");
        assert_eq!(b.call("sell.send", json!({ "ids": [id] }))["sent"], 0);
        b.call("sell.number_pick", json!({ "order": id, "keep": "alone" }));
        assert_eq!(plan()[0]["state"], "ready");
        b.call("sell.numbers_read", json!({ "text": "ON1 이서현 한진 512088417702" }));
        assert_eq!(plan().as_array().unwrap().iter().map(|p| p["state"].as_str().unwrap()).collect::<Vec<_>>(), ["ask", "ready"]);
        let second = plan()[0]["numbers"][1]["id"].clone();
        b.call("sell.number_pick", json!({ "order": id, "keep": second }));
        assert_eq!((&plan()[0]["state"], &plan()[0]["numbers"][0]["tracking"], &plan()[0]["together"]), (&json!("ready"), &json!("512088417702"), &json!(true)));
    }

    #[test]
    fn a_partly_canceled_order_counts_what_is_left() {
        let (b, m) = bench();
        lock(&m).sheets = vec![sheet("INSTRUCT", 1)];
        b.call("sell.collect", json!({}));
        assert_eq!((&orders(&b)[0]["qty"], &orders(&b)[0]["amount"], &orders(&b)[0]["state"]), (&json!(1), &json!(19000), &json!("wait")));
        lock(&m).sheets = vec![sheet("INSTRUCT", 2)];
        b.call("sell.collect", json!({}));
        assert!(orders(&b).is_empty());
    }

    #[test]
    fn new_orders_are_told_once_and_not_the_first_ones() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("N1", "이서현", "컵", "PAYED")];
        collect::run(&b.app, true, true).unwrap();
        assert!(lock(&b.notices).is_empty());
        lock(&m).orders.push(naver_order("N2", "박민수", "컵", "PAYED"));
        for _ in 0..2 {
            collect::run(&b.app, true, true).unwrap();
        }
        assert_eq!(lock(&b.notices).iter().map(|n| (n["key"].clone(), n["vars"]["n"].clone())).collect::<Vec<_>>(), [(json!("notice.orders"), json!(1))]);
    }

    #[test]
    fn what_is_left_of_the_money() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("N1", "이서현", "컵", "PAYED"), naver_order("N2", "박민수", "컵", "PURCHASE_DECIDED")];
        lock(&m).sheets = vec![sheet("ACCEPT", 0)];
        b.call("sell.collect", json!({}));
        let goods = b.call("sell.orders", json!({}))["goods"].clone();
        let cup = goods.as_array().unwrap().iter().find(|g| g["name"] == "컵").unwrap()["id"].clone();
        b.call("sell.goods_save", json!({ "id": cup, "supplier": "머그상사", "cost": 4000, "ship_cost": 3000 }));
        b.call("sell.ads_daily", json!({ "store": 1, "amount": 0 }));
        let p = b.call("sell.profit", json!({}));
        assert_eq!(p["stores"][0], json!({ "id": 1, "market": "naver", "name": p["stores"][0]["name"], "gone": false, "sales": 20000, "fee": 1000, "goods": 8000, "ship": 0, "ads": 0, "left": 11000, "unknown": 0, "guessed": false }));
        // Coupang does not tell its fee with the order: 11% is a guess, and is said to be one.
        assert_eq!((&p["stores"][1]["fee"], &p["stores"][1]["guessed"], &p["stores"][1]["unknown"]), (&json!(4180), &json!(true), &json!(1)));
        assert_eq!((&p["items"][0]["qty"], p["items"].as_array().unwrap().len()), (&json!(2), 2));
    }

    fn second_naver(b: &Bench) {
        b.call("stores.connect", json!({ "market": "naver", "name": "둘째 네이버", "keys": { "id": "client456", "secret": NAVER_SECRET } }));
    }

    #[test]
    fn stores_of_one_marketplace_are_kept_apart() {
        let (b, m) = bench();
        second_naver(&b);
        b.call("stores.connect", json!({ "market": "coupang", "name": "쿠팡점", "keys": { "vendor": "A00099999", "access": "ak2", "secret": "sk2" } }));
        let names: Vec<_> = b.call("state", json!({}))["stores"].as_array().unwrap().iter().map(|s| s["name"].clone()).collect();
        assert_eq!((&names[1], &names[3]), (&json!("쿠팡점"), &json!("쿠팡점 2")));

        let id = product(&b);
        assert_eq!(b.call("reg.send", json!({ "id": id, "store": 2 }))["state"], "wait");
        assert_eq!(lock(&m).body("/seller-products")["vendorUserId"], "wing");
        lock(&m).coupang_product = None;
        assert_eq!(b.app.call("reg.send", &json!({ "id": id, "store": 4 })).unwrap_err(), user("error.need_wing"));
        let mut seller = b.call("reg.list", json!({}))["seller"].clone();
        seller["wing_ids"]["4"] = json!("second");
        b.call("seller.save", json!({ "seller": seller }));
        b.call("reg.send", json!({ "id": id, "store": 4 }));
        let body = lock(&m).body("/seller-products");
        assert_eq!((&body["vendorUserId"], &body["vendorId"]), (&json!("second"), &json!("A00099999")));

        let day = |n: u64| (crate::sell::collect::today() - Days::new(n)).format("%Y%m%d").to_string();
        for (store, won) in [(2, 1000), (4, 500)] {
            let file = b.app.data().join(format!("{store}.csv"));
            std::fs::write(&file, format!("날짜,광고비\n{},{won}\n", day(0))).unwrap();
            b.call("sell.ads_read", json!({ "path": file, "store": store }));
            assert_eq!(b.app.call("sell.ads_read", &json!({ "path": file, "store": 1 })).unwrap_err(), user("error.gone"));
        }
        b.call("sell.ads_daily", json!({ "store": 3, "amount": 10 }));
        let ads = |b: &Bench| b.call("sell.profit", json!({}))["stores"].as_array().unwrap().iter().map(|s| (s["id"].as_i64().unwrap(), s["ads"].as_i64().unwrap())).collect::<Vec<_>>();
        let days = i64::from(chrono::Datelike::day(&crate::sell::collect::today()));
        assert_eq!(ads(&b), [(1, 0), (2, 1000), (3, 10 * days), (4, 500)]);
        // The same order as the stores have everywhere else.
        let listed: Vec<_> = b.call("state", json!({}))["stores"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect();
        assert_eq!(ads(&b).iter().map(|s| s.0).collect::<Vec<_>>(), listed);

        // What a store spent stays in its month after it leaves, and is not counted twice when it is back.
        b.call("stores.remove", json!({ "id": 3 }));
        assert_eq!(ads(&b).last(), Some(&(3, 10 * days)));
        assert!(b.app.call("sell.ads_daily", &json!({ "store": 3, "amount": 0 })).is_err());
        second_naver(&b);
        b.call("sell.ads_daily", json!({ "store": 3, "amount": 10 }));
        assert_eq!(ads(&b)[2], (3, 10 * days));

        // The same store under a new key comes with a new number.
        b.call("stores.remove", json!({ "id": 3 }));
        b.call("stores.connect", json!({ "market": "naver", "name": "새 키", "keys": { "id": "client789", "secret": NAVER_SECRET } }));
        b.call("sell.ads_daily", json!({ "store": 5, "amount": 10 }));
        assert_eq!(ads(&b).iter().filter(|s| s.0 == 3 || s.0 == 5).map(|s| s.1).sum::<i64>(), 10 * days);
        // And back under the first key.
        b.call("stores.remove", json!({ "id": 5 }));
        second_naver(&b);
        b.call("sell.ads_daily", json!({ "store": 3, "amount": 10 }));
        assert_eq!(ads(&b).iter().filter(|s| s.0 == 3 || s.0 == 5).map(|s| s.1).sum::<i64>(), 10 * days);
        // One that was here all along still counts from the start of the month.
        b.call("sell.ads_daily", json!({ "store": 1, "amount": 10 }));
        assert_eq!(ads(&b)[0], (1, 10 * days));
    }

    #[test]
    fn a_store_that_leaves_takes_no_days_from_the_other() {
        let (b, _) = bench();
        second_naver(&b);
        let days = i64::from(chrono::Datelike::day(&crate::sell::collect::today()));
        b.call("sell.ads_daily", json!({ "store": 1, "amount": 10 }));
        b.call("stores.remove", json!({ "id": 1 }));
        for _ in 0..2 {
            b.call("sell.ads_daily", json!({ "store": 3, "amount": 50 }));
            let p = b.call("sell.profit", json!({}));
            assert_eq!((&p["stores"][1]["ads"], &p["stores"][2]["ads"]), (&json!(50 * days), &json!(10 * days)));
        }
    }

    #[test]
    fn sales_of_a_store_nobody_can_name_are_still_counted() {
        let (b, m) = bench();
        lock(&m).orders = vec![naver_order("N1", "이서현", "컵", "PAYED")];
        b.call("sell.collect", json!({}));
        b.call("stores.remove", json!({ "id": 1 }));
        b.sql("DELETE FROM left_stores");
        let gone = b.call("sell.profit", json!({}))["stores"][1].clone();
        assert_eq!((&gone["market"], &gone["name"], &gone["sales"]), (&json!("naver"), &json!(""), &json!(10000)));
    }

    #[test]
    fn a_file_outside_the_plugin_is_not_read() {
        let (b, _) = bench();
        assert_eq!(b.app.call("sell.numbers_read", &json!({ "path": "/etc/hosts" })).unwrap_err(), user("error.file"));
    }

    #[test]
    fn pictures_nobody_uses_go_away() {
        let (b, _) = bench();
        let id = product(&b);
        b.call("photos.add", json!({ "data": PIXEL, "w": 1, "h": 1, "thumb": PIXEL }));
        b.sql("UPDATE photos SET made_at = 0");
        crate::photos::sweep(&b.app).unwrap();
        assert_eq!(b.call("photos.thumbs", json!({ "ids": [1, 2] }))["photos"].as_array().unwrap().len(), 1);
        assert_eq!(b.call("reg.get", json!({ "id": id }))["body"]["photos"], json!([1]));
    }

    #[test]
    fn long_work_is_answered_when_it_is_done() {
        let b = Bench::new();
        let job = crate::jobs::start(&b.app, "state".into(), json!({})).unwrap()["job"].clone();
        assert!(crate::jobs::wait(&b.app, &json!({ "job": job })).unwrap()["value"]["stores"].is_array());
        let job = crate::jobs::start(&b.app, "reg.list".into(), json!({})).unwrap()["job"].clone();
        assert_eq!(crate::jobs::wait(&b.app, &json!({ "job": job })).unwrap_err(), user("error.not_added"));
    }
}

/// The real FTP client against a small server on this computer.
mod ftp {
    use super::*;
    use crate::reg::PhotoHost;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use suppaftp::rustls::pki_types::PrivatePkcs8KeyDer;
    use suppaftp::rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};

    trait Wire: Read + Write {}
    impl<T: Read + Write> Wire for T {}
    type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

    fn wrap(t: TcpStream, tls: Option<&Arc<ServerConfig>>) -> Box<dyn Wire> {
        match tls {
            Some(c) => Box::new(StreamOwned::new(ServerConnection::new(c.clone()).unwrap(), t)),
            None => Box::new(t),
        }
    }

    fn line(w: &mut dyn Wire) -> Option<String> {
        let (mut out, mut b) = (vec![], [0]);
        while w.read(&mut b).ok()? == 1 && b[0] != b'\n' {
            out.push(b[0]);
        }
        (!out.is_empty()).then(|| String::from_utf8(out).unwrap().trim().to_string())
    }

    /// What the server answers to a wish for encryption.
    #[derive(Clone, Copy, PartialEq)]
    enum Tls {
        Yes,
        No,
        Never,
        Busy,
        Gone,
    }

    fn talk(t: TcpStream, can: Tls, tls: Arc<ServerConfig>, files: &Files) {
        let (raw, mut safe, mut data) = (t.try_clone().unwrap(), None, None);
        let mut w = wrap(t, None);
        w.write_all(b"220 hi\r\n").unwrap();
        while let Some(said) = line(w.as_mut()) {
            let (verb, rest) = said.split_once(' ').unwrap_or((&said, ""));
            let reply = match (verb, rest) {
                ("AUTH", _) if can == Tls::Gone => return,
                ("AUTH", _) if can == Tls::Busy => "421 later".into(),
                ("AUTH", _) if can == Tls::Never => "534 not by our rules".into(),
                ("AUTH", _) if can == Tls::Yes => {
                    w.write_all(b"234 go\r\n").unwrap();
                    safe = Some(tls.clone());
                    w = wrap(raw.try_clone().unwrap(), safe.as_ref());
                    continue;
                }
                ("PBSZ" | "PROT" | "TYPE", _) => "200 ok".into(),
                ("USER", _) => {
                    lock(files).insert("user".into(), vec![]);
                    "331 pass".into()
                }
                ("PASS", "right") => "230 in".into(),
                ("CWD", "/goods") | ("DELE", _) => {
                    files.lock().unwrap().remove(rest);
                    "250 ok".into()
                }
                ("PASV", _) => {
                    let l = TcpListener::bind("127.0.0.1:0").unwrap();
                    let port = l.local_addr().unwrap().port();
                    data = Some(l);
                    // Some hostings say an address of their inner network here.
                    format!("227 Entering Passive Mode (10,0,0,1,{},{})", port >> 8, port & 255)
                }
                ("STOR", name) => {
                    w.write_all(b"150 send\r\n").unwrap();
                    let mut got = vec![];
                    wrap(data.take().unwrap().accept().unwrap().0, safe.as_ref()).read_to_end(&mut got).unwrap();
                    files.lock().unwrap().insert(name.into(), got);
                    "226 kept".into()
                }
                ("PASS", _) => "530 no".into(),
                ("CWD", _) => "550 no".into(),
                ("QUIT", _) => "221 bye".into(),
                _ => "502 what".to_string(),
            };
            if w.write_all(format!("{reply}\r\n").as_bytes()).is_err() {
                return;
            }
        }
    }

    /// The server's port, what is kept there, and a client that trusts it.
    fn server(can: Tls) -> (u16, Files, hosting::Real) {
        let own = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(own.cert.der().clone()).unwrap();
        #[expect(deprecated, reason = "as in the client")]
        let config = ServerConfig::builder().with_no_client_auth().with_single_cert(vec![own.cert.der().clone()], PrivatePkcs8KeyDer::from(own.signing_key.serialize_der()).into()).unwrap();
        let config = Arc::new(config);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, files) = (l.local_addr().unwrap().port(), Files::default());
        let kept = files.clone();
        std::thread::spawn(move || l.incoming().flatten().for_each(|t| talk(t, can, config.clone(), &kept)));
        (port, files, hosting::Real { roots })
    }

    fn login(port: u16) -> Login {
        Login { host: PhotoHost { ftp: format!("ftp://localhost:{port}/"), user: "shop".into(), dir: "/goods".into(), ..PhotoHost::default() }, pass: "right".into() }
    }

    #[test]
    fn sends_over_an_encrypted_connection() {
        let (port, files, client) = server(Tls::Yes);
        let photos = [("a.jpg".to_string(), vec![7; 300_000]), ("b.jpg".to_string(), b"\r\n\n".to_vec())];
        client.put(&login(port), &photos).unwrap();
        lock(&files).remove("user");
        assert_eq!(*lock(&files), HashMap::from(photos));
        client.remove(&login(port), "a.jpg").unwrap();
        lock(&files).remove("user");
        assert_eq!(lock(&files).len(), 1);
        assert_eq!(hosting::Real::default().put(&login(port), &[]), Err(Fail::Cert), "a certificate nobody vouches for");
        assert_eq!(lock(&files).len(), 1, "it hears no name and no password");
    }

    #[test]
    fn sends_the_password_openly_only_when_agreed() {
        let (port, files, client) = server(Tls::No);
        let (one, mut to) = ([("a.jpg".to_string(), vec![7; 300_000])], login(port));
        assert_eq!(client.put(&to, &one), Err(Fail::Plain));
        assert!(lock(&files).is_empty(), "it hears no name and no password");
        let (refuses, _, any) = server(Tls::Never);
        assert_eq!(any.put(&login(refuses), &one), Err(Fail::Plain));
        for can in [Tls::Busy, Tls::Gone] {
            let (port, heard, client) = server(can);
            assert_eq!(client.put(&login(port), &one), Err(Fail::Offline), "a broken line is no reason to go without encryption");
            assert!(lock(&heard).is_empty());
        }
        to.host.plain = true;
        client.put(&to, &one).unwrap();
        assert_eq!(lock(&files)["a.jpg"].len(), 300_000);
        to.host.dir = "/none".into();
        assert_eq!(client.put(&to, &one), Err(Fail::Folder));
        to.pass = "wrong".into();
        assert_eq!(client.put(&to, &one), Err(Fail::Login));
        to.host.ftp = "localhost:1".into();
        assert_eq!(client.put(&to, &one), Err(Fail::Offline));
    }
}

/// What is asked after the answer counts as use of the plugin, and the app updates only a plugin at rest.
#[test]
fn a_tick_reads_the_keys_before_it_is_answered() {
    let b = Bench::new();
    b.call("features.set", json!({ "id": "sell", "on": true }));
    b.call("stores.connect", naver_args());
    b.answers(|r| if r.url.contains("last-changed-statuses") { (200, json!({ "data": { "lastChangeStatuses": [] } })) } else { works(r) });
    let (answered, late) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(vec![])));
    let (told, asked, app) = (answered.clone(), late.clone(), lock(&b.app.host.stand_in).clone().unwrap());
    *lock(&b.app.host.stand_in) = Some(Arc::new(move |method, p| {
        if method == "host.secret" {
            std::thread::sleep(std::time::Duration::from_millis(30));
            lock(&asked).push(told.load(Ordering::SeqCst));
        }
        app(method, p)
    }));
    let read = || crate::db::setting(&b.app.db().unwrap(), "orders.1.at").unwrap().is_some();
    assert!(!read());
    b.app.handle("tick", &json!({})).unwrap();
    answered.store(true, Ordering::SeqCst);
    let began = std::time::Instant::now();
    while !read() {
        assert!(began.elapsed().as_secs() < 20, "the orders were not read");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(*lock(&late), [false]);
    // What a person began still asks the app, which then leaves the plugin running.
    b.call("stores.check", json!({ "id": 1 }));
    assert_eq!(*lock(&late), [false, true]);
}

#[test]
fn a_key_read_ahead_gives_way_to_a_new_one() {
    let b = Bench::new();
    let host = &b.app.host;
    host.set_secret("k", Some("old")).unwrap();
    let app_side = lock(&host.stand_in).clone();
    let keys = host.ahead(&["k".into()]);
    std::thread::scope(|s| {
        s.spawn(|| {
            keys.hold();
            *lock(&host.stand_in) = Some(Arc::new(|_, _| Err("asked again".into())));
            assert_eq!(host.secret("k").unwrap(), Some("old".to_string()));
            *lock(&host.stand_in) = app_side.clone();
            host.set_secret("k", Some("new")).unwrap();
            assert_eq!(host.secret("k").unwrap(), Some("new".to_string()));
        });
    });
}
