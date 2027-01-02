use super::*;
use crate::net::{Mock, Req, Resp, ok};
use crate::rpc::lock;
use std::sync::Mutex;

/// A channel desk whose answers the test sets, and an app that keeps secrets and writes drafts.
struct Desk {
    app: Arc<App>,
    c: Connection,
    status: Arc<Mutex<u16>>,
    secrets: Arc<Mutex<HashMap<String, String>>>,
    /// What the model was given.
    asked: Arc<Mutex<Vec<Value>>>,
}

fn said_(id: &str, at: &str, me: bool, text: &str) -> Said {
    Said { ext_id: id.into(), at: if at.is_empty() { String::new() } else { format!("2026-12-26T{at}:00Z") }, me, text: text.into(), file: false }
}

fn ask(ext_id: &str, who: Person, messages: Vec<Said>) -> Ask {
    Ask { ext_id: ext_id.into(), who, messages, ..Default::default() }
}

fn mail_of(name: &str, email: &str) -> Person {
    Person { name: name.into(), email: email.into(), ..Default::default() }
}

impl Desk {
    fn open() -> Self {
        let status = Arc::new(Mutex::new(200));
        let now = status.clone();
        let app = App::test(Box::new(Mock::new(move |r: &Req| match *lock(&now) {
            200 if r.url.contains("/channel") => ok(json!({ "channel": { "id": "c", "name": r.headers.iter().find(|h| h.0.eq_ignore_ascii_case("x-access-key")).unwrap().1 } })),
            200 => ok(json!({ "message": { "id": "m-9" } })),
            n => Resp { status: n, ..Default::default() },
        })));
        let secrets: Arc<Mutex<HashMap<String, String>>> = Arc::default();
        let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
        let (kept, seen) = (secrets.clone(), asked.clone());
        *lock(&app.host.stand_in) = Some(Arc::new(move |method: &str, p: &Value| {
            let key = s(p, "key");
            Ok(match method {
                "host.secret" => json!({ "value": lock(&kept).get(&key) }),
                "host.set_secret" => {
                    match p["value"].as_str() {
                        Some(v) => lock(&kept).insert(key, v.into()),
                        None => lock(&kept).remove(&key),
                    };
                    Value::Null
                }
                "host.model_json" => {
                    let input: Value = serde_json::from_str(&s(p, "input")).unwrap();
                    lock(&seen).push(input.clone());
                    if input.to_string().contains("모델이 못 읽는 글") {
                        return Err("no".into());
                    }
                    json!({ "value": { "kind": "ship", "reply": "확인해 보겠습니다" } })
                }
                _ => return Err("not here".into()),
            })
        }));
        let c = app.db().unwrap();
        c.execute("INSERT INTO jobs (id, is_on) VALUES ('inquiries.draft', 0)", []).unwrap();
        c.execute("INSERT INTO inlets (id, kind, name, who, created_at) VALUES ('box', 'channel', '채널톡', 'key-1', ?1)", [crate::util::now()]).unwrap();
        lock(&secrets).extend([("inlet.box.access_key".into(), "key-1".into()), ("inlet.box.access_secret".into(), "s".into())]);
        Desk { app, c, status, secrets, asked }
    }

    fn take(&self, asks: &[Ask]) -> usize {
        take(&self.c, &inlet(&self.c, "box").unwrap(), asks).unwrap()
    }

    fn row(&self, n: usize) -> Value {
        rows(&self.c, 10, false).unwrap()[n].clone()
    }

    fn state(&self) -> String {
        s(&self.row(0), "state")
    }

    fn call(&self, name: &str, args: Value) -> Rpc {
        call(&self.app, name, &args)
    }

    /// One order of Han Jiwoo.
    fn order(&self) {
        self.c
            .execute_batch(
                "INSERT INTO channels (id, kind, name, currency, fee, is_on, config, pos) VALUES ('shop', 'sheet', '상점', 'KRW', 0, 1, '{}', 1);
                 INSERT INTO buyers (id, no, name, tel, email, first_at, last_at) VALUES ('b', 'B1', '한지우', '010-0000-1204', 'jiwoo@example.com', '2026-12-01', '2026-12-26');
                 INSERT INTO products (id, no, name, created_at, updated_at) VALUES ('p', 'P1', '접이식 우산', '2026-12-01', '2026-12-01');
                 INSERT INTO orders (id, channel_id, ext_id, no, at, buyer_id, currency, rate, to_name, to_tel) VALUES ('o', 'shop', 'o', '20261226001', '2026-12-26T00:00:00Z', 'b', 'KRW', 1, '한지우', '010-0000-1204');
                 INSERT INTO order_lines (id, order_id, ext_id, given, qty, amount, product_id, state) VALUES ('l', 'o', '1', '접이식 우산', 1, 14200, 'p', 'moving');",
            )
            .unwrap();
    }
}

#[test]
fn only_a_newer_answer_counts_as_one() {
    let d = Desk::open();
    let who = Person::default;
    assert_eq!(d.take(&[ask("a", who(), vec![said_("1", "10:00", false, "언제 와요?")])]), 1);
    assert_eq!(d.take(&[ask("a", who(), vec![said_("1", "10:00", false, "언제 와요?"), said_("2", "10:05", true, "내일 와요")])]), 0);
    assert_eq!(d.state(), "sent");
    // The answer the shop gave before is no answer to what the customer says now.
    assert_eq!(d.take(&[ask("a", who(), vec![said_("3", "10:10", false, "몇 시요?")])]), 1);
    assert_eq!(d.take(&[ask("a", who(), vec![said_("2", "10:05", true, "내일 와요")])]), 0);
    assert_eq!(d.state(), "new");
    assert_eq!(d.take(&[ask("a", who(), vec![said_("1.5", "10:02", true, "늦게 읽힌 답")])]), 0);
    assert_eq!(d.state(), "new");
    // What a person opened again stays open when nothing new came.
    d.take(&[ask("a", who(), vec![said_("4", "10:20", true, "3시요")])]);
    d.call("reopen", json!({ "id": d.row(0)["id"] })).unwrap();
    d.take(&[ask("a", who(), vec![said_("4", "10:20", true, "3시요")])]);
    assert_eq!(d.state(), "new");
}

#[test]
fn a_closed_or_deleted_conversation_does_not_wait() {
    let d = Desk::open();
    let closed = |id: &str, m: Vec<Said>| Ask { closed: true, ..ask(id, Person::default(), m) };
    d.take(&[ask("a", Person::default(), vec![said_("1", "10:00", false, "언제 와요?")])]);
    d.take(&[closed("a", vec![])]);
    assert_eq!(d.state(), "done");
    assert_eq!(d.take(&[closed("b", vec![said_("1", "11:00", false, "됐어요")])]), 0);
    assert_eq!(d.row(0)["state"], "done");
}

#[test]
fn messages_without_a_time_keep_their_order() {
    let d = Desk::open();
    d.take(&[ask("a", Person::default(), vec![said_("q", "", false, "언제 와요?"), said_("a", "10:00", true, "내일요")])]);
    assert_eq!(d.state(), "sent");
    d.take(&[ask("b", Person::default(), vec![said_("q", "09:00", false, "언제 와요?"), said_("a", "", true, "내일요")])]);
    assert!(rows(&d.c, 10, false).unwrap().iter().all(|r| r["state"] == "sent" && r["at"].as_str().unwrap().len() == 16));
}

#[test]
fn an_answer_that_may_have_gone_out_is_not_sent_twice() {
    let d = Desk::open();
    d.take(&[ask("a", Person::default(), vec![said_("1", "10:00", false, "언제 와요?")])]);
    let id = d.row(0)["id"].clone();
    let send = |text: &str, again: bool| send(&d.app, &json!({ "id": id, "text": text, "again": again })).map_err(|e| e.1);
    // Refused: nothing went out, so it can be sent again.
    *lock(&d.status) = 429;
    assert!(send("내일 와요", false).is_err());
    assert_eq!(d.row(0)["tried"], Value::Null);
    // No answer: it may be there.
    *lock(&d.status) = 0;
    assert_eq!(send("내일 와요", false), Err("error.maybe_sent".into()));
    assert_eq!(d.row(0)["tried"]["text"], "내일 와요");
    *lock(&d.status) = 200;
    assert_eq!(send("내일 와요", false), Err("error.maybe_sent".into()));
    // A second one that is refused says nothing about the first.
    *lock(&d.status) = 429;
    assert!(send("다시 보내요", true).is_err());
    assert_eq!(d.row(0)["tried"]["text"], "내일 와요");
    // The service shows it, so it had gone out.
    d.take(&[ask("a", Person::default(), vec![said_("9", "10:30", true, "내일 와요")])]);
    assert_eq!((d.state().as_str(), &d.row(0)["tried"]), ("sent", &Value::Null));
    assert_eq!(send("내일 와요", true), Err("error.answered".into()));
}

#[test]
fn an_answer_typed_here_shows_once_when_it_comes_back() {
    let d = Desk::open();
    d.take(&[ask("a", Person::default(), vec![said_("1", "10:00", false, "언제 와요?")])]);
    let id = d.row(0)["id"].clone();
    d.call("finish", json!({ "id": id, "state": "sent", "text": "내일 와요.\n감사합니다" })).unwrap();
    let back = ask("a", Person::default(), vec![said_("9", "10:30", true, "내일 와요. 감사합니다")]);
    for _ in 0..2 {
        d.take(std::slice::from_ref(&back));
    }
    assert_eq!(d.row(0)["talk"].as_array().unwrap().len(), 2);
}

#[test]
fn an_order_of_someone_else_is_not_told() {
    let d = Desk::open();
    d.order();
    let q = |id: &str, who: Person| ask(id, who, vec![said_("1", "10:00", false, "20261226001 언제 와요?")]);
    d.take(&[q("mine", mail_of("", "Jiwoo@example.com"))]);
    assert_eq!((&d.row(0)["other"], &d.row(0)["buyer_id"], &d.row(0)["product_id"]), (&json!(false), &json!("b"), &json!("p")));
    d.c.execute("DELETE FROM inquiry_messages", []).unwrap();
    d.c.execute("DELETE FROM inquiries", []).unwrap();

    d.take(&[q("theirs", mail_of("김하늘", "kim@example.com"))]);
    let r = d.row(0);
    assert_eq!((&r["other"], &r["buyer_id"], &r["product_id"], &r["order"]["no"]), (&json!(true), &Value::Null, &Value::Null, &json!("20261226001")));
    draft_all(&d.app).unwrap();
    let given = lock(&d.asked)[0].clone();
    assert_eq!((&given["order"], &given["order_of_someone_else"], &given["product"]), (&Value::Null, &json!(true), &Value::Null));
    // A person who knows better says so.
    d.call("same", json!({ "id": r["id"] })).unwrap();
    assert_eq!((&d.row(0)["other"], &d.row(0)["buyer_id"], &d.row(0)["product_id"]), (&json!(false), &json!("b"), &json!("p")));
    d.take(&[q("abroad", Person { tel: "+82 10-0000-1204".into(), ..Default::default() })]);
    // One without a name was put in by the shop itself.
    d.take(&[q("pasted", Person::default())]);
    assert!(rows(&d.c, 10, false).unwrap().iter().all(|r| r["other"] == false));
}

#[test]
fn one_draft_that_fails_does_not_stop_the_rest() {
    let d = Desk::open();
    let asks: Vec<Ask> = (0..40)
        .map(|n| ask(&n.to_string(), Person::default(), vec![said_("1", &format!("10:{n:02}"), false, if n % 5 == 0 { "모델이 못 읽는 글" } else { "언제 와요?" })]))
        .collect();
    d.take(&asks);
    let _ = draft_all(&d.app);
    let list = rows(&d.c, 50, false).unwrap();
    assert_eq!(list.iter().filter(|r| r["draft"] == "확인해 보겠습니다").count(), 32);
    // Three tries at most for one of them.
    for _ in 0..12 {
        let _ = draft_all(&d.app);
    }
    assert_eq!(lock(&d.asked).len(), 32 + 8 * 3);
}

#[test]
fn a_draft_from_outside_does_not_replace_a_hand_written_one() {
    let d = Desk::open();
    d.take(&[ask("a", Person::default(), vec![said_("1", "10:00", false, "언제 와요?")])]);
    let id = s(&d.row(0), "id");
    offer_draft(&d.c, &id, "바깥 초안").unwrap();
    assert_eq!((&d.row(0)["draft"], &d.row(0)["draft_by"]), (&json!("바깥 초안"), &json!("ai")));
    draft_all(&d.app).unwrap();
    assert_eq!(d.row(0)["draft"], "바깥 초안");
    set_draft(&d.c, &id, "내가 쓴 답").unwrap();
    assert_eq!(offer_draft(&d.c, &id, "x").unwrap_err().1, "error.hand_draft");
    set_draft(&d.c, &id, "").unwrap();
    offer_draft(&d.c, &id, "010-0000-1204 로 전화 주세요").unwrap();
    assert_eq!(rows(&d.c, 1, true).unwrap()[0]["draft"], "[phone] 로 전화 주세요");
}

#[test]
fn another_account_is_another_inlet() {
    let d = Desk::open();
    d.take(&[ask("a", Person::default(), vec![said_("1", "10:00", false, "언제 와요?")])]);
    let save = |key: &str| inlet_save(&d.app, &json!({ "id": "box", "kind": "channel", "name": "상담", "values": { "access_key": key, "access_secret": "s2" } }), true).unwrap();
    d.c.execute("UPDATE inlets SET cursor = '{\"at\":1}' WHERE id = 'box'", []).unwrap();
    assert_eq!(save("key-1")["id"], "box");
    let new = s(&save("key-2"), "id");
    assert_ne!(new, "box");
    let list = inlet_rows(&d.c).unwrap();
    assert_eq!((list.len(), &list[0]["id"], &list[0]["who"]), (1, &json!(new), &json!("key-2")));
    let kept = lock(&d.secrets);
    assert_eq!(kept.get(&format!("inlet.{new}.access_key")).map(String::as_str), Some("key-2"));
    assert!(!kept.keys().any(|k| k.starts_with("inlet.box.")));
    let cursor: String = d.c.query_row("SELECT cursor FROM inlets WHERE id = ?1", [&new], |r| r.get(0)).unwrap();
    assert_eq!(cursor, "null");
}

/// What is asked after the answer counts as use of the plugin, and the app updates only a plugin at rest.
#[test]
fn a_tick_reads_the_keys_before_it_is_answered() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let d = Desk::open();
    for (id, _) in jobs::JOBS {
        d.c.execute("INSERT OR REPLACE INTO jobs (id, is_on) VALUES (?1, ?2)", (id, id == "inquiries.pull")).unwrap();
    }
    let (answered, late) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(vec![])));
    let (told, asked, app) = (answered.clone(), late.clone(), lock(&d.app.host.stand_in).clone().unwrap());
    *lock(&d.app.host.stand_in) = Some(Arc::new(move |method: &str, p: &Value| {
        if method == "host.secret" {
            std::thread::sleep(std::time::Duration::from_millis(30));
            lock(&asked).push((s(p, "key"), told.load(Ordering::SeqCst)));
        }
        app(method, p)
    }));
    d.app.handle("tick", &json!({})).unwrap();
    answered.store(true, Ordering::SeqCst);
    let read = || db::one(&d.c, "SELECT error FROM jobs WHERE id = 'inquiries.pull' AND last_at IS NOT NULL", [], |r| r.get::<_, String>(0)).unwrap();
    let began = std::time::Instant::now();
    while read().is_none() {
        assert!(began.elapsed().as_secs() < 20, "the inquiries were not read");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(read().unwrap(), "");
    assert_eq!(*lock(&late), [("inlet.box.access_key".to_string(), false), ("inlet.box.access_secret".to_string(), false)]);
}

#[test]
fn a_key_read_ahead_gives_way_to_a_new_one() {
    let d = Desk::open();
    let host = &d.app.host;
    host.set_secret("k", Some("old")).unwrap();
    let app_side = lock(&host.stand_in).clone();
    let keys = host.ahead(&["k".into()]);
    std::thread::scope(|s| {
        s.spawn(|| {
            keys.hold();
            *lock(&host.stand_in) = Some(Arc::new(|_, _| Err("asked again".into())));
            assert_eq!(host.secret("k"), Some("old".to_string()));
            *lock(&host.stand_in) = app_side.clone();
            host.set_secret("k", Some("new")).unwrap();
            assert_eq!(host.secret("k"), Some("new".to_string()));
        });
    });
}
