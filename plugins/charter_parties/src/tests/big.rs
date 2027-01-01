use super::*;
use crate::store;
use plugin_kit::rusqlite::params;
use std::time::Instant;

#[test]
fn five_thousand_charters_answer_within_a_second() {
    let app = app();
    let tc = make(&app, "tc", "in", json!({ "vessel": "Solbaram", "party": "Narae", "delivery": { "est": "2026-06-01 00:00" }, "period": { "min": 11, "max": 13 }, "hire": [{ "id": "h1", "rate": "12500" }],
        "notices": [{ "id": "n1", "at": "redelivery", "days": 20 }, { "id": "n2", "at": "redelivery", "days": 10 }], "comms": [{ "id": "c1", "name": "B", "rate": "1.25" }] }));
    let voyage = make(&app, "voyage", "out", json!({ "cargo": "Wheat", "party": "Dure", "qty": "50000", "laycan": { "from": "2027-02-01 00:00", "to": "2027-02-10 23:59" }, "freight": [{ "id": "r1", "rate": "28.5" }] }));
    app.write(|c| {
        for (id, n) in [(&tc["id"], 2_500), (&voyage["id"], 2_498)] {
            c.execute(
                "WITH RECURSIVE k(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM k WHERE i < ?2) INSERT INTO contracts (kind, side, no, status, firm, vessel, party, doc, at, changed)
                 SELECT kind, side, no || '-' || i, status, 1, vessel, party, replace(doc, 'Narae', 'Narae ' || i), at, changed FROM contracts, k WHERE id = ?1",
                params![id.as_i64(), n],
            )?;
        }
        plugin_kit::db::bump(c)?;
        Ok(Value::Null)
    })
    .unwrap();
    // The debug build is many times slower than the one people get, so there this only finds what grows out of hand.
    let most = if cfg!(debug_assertions) { 20_000 } else { 1_000 };
    let mut slow = vec![];
    for (method, args) in [
        ("state", json!({})), ("due", json!({})), ("list", json!({ "sort": ["rate", true], "q": "narae" })), ("widget", json!({ "what": "hire" })), ("widget", json!({ "what": "next" })),
        ("schedule", json!({ "what": "hire" })), ("schedule", json!({ "what": "vessels" })), ("options", json!({})), ("suggest", json!({ "field": "party", "q": "na" })), ("open", json!({ "id": 1 })),
    ] {
        app.write(|c| Ok(json!(plugin_kit::db::bump(c)?))).unwrap();
        let begin = Instant::now();
        call(&app, method, args.clone());
        let took = begin.elapsed().as_millis();
        println!("{method} {args}: {took} ms");
        if took > most {
            slow.push(format!("{method} {took} ms"));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
    assert_eq!(refused(&app, "save", json!({ "id": null, "kind": "tc", "side": "in", "set": [{ "at": "*", "value": { "vessel": "One more" } }] })), "error.limit_contracts");
    assert_eq!(store::all(&app).unwrap().charters().count(), 5_000);
}

/// Numbers that look random, the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn value(&mut self, deep: usize) -> Value {
        let words = ["", "tc", "voyage", "coa", "in", "out", "used", "open", "paid", "done", "2027-01-31 06:00", "2100-12-31", "1990-01-01 00:00", "999999999999", "-999999999999.9999", "0.0001", "1e9", "NaN", "month", "🚢가나다",
            "delivery", "redelivery", "20/10/5", "h1", "n1", "e1", "hire/+", "*", "delivery/act", "period/max", "notices/n1/days", "\u{0}\u{202e}x", "USD", "JPY", "Asia/Seoul", "laycan", "terms", "duties", "liftings", "ko"];
        match self.roll(if deep == 0 { 8 } else { 11 }) {
            0 => Value::Null,
            1 => json!(self.roll(2) == 0),
            2 => json!(self.roll(16) as i64 - 2),
            3 => json!([i64::MAX, i64::MIN, 0, 400, 100_000][self.roll(5)]),
            4 => json!(1.5e300),
            5..=7 => json!(words[self.roll(words.len())]),
            8 => (0..self.roll(4)).map(|_| self.value(deep - 1)).collect(),
            _ => self.object(deep - 1),
        }
    }

    fn object(&mut self, deep: usize) -> Value {
        const KEYS: &[&str] = &["id", "n", "kind", "side", "set", "at", "value", "old", "doc", "status", "ids", "what", "text", "days", "start", "qty", "rows", "v", "once", "ext", "buy", "state", "told", "task", "name", "base", "date", "contract",
            "template", "file", "token", "url", "data", "last", "view", "filter", "sort", "group", "cols", "from", "to", "field", "q", "items", "notice", "lang", "turns", "limit", "before", "amount", "why", "cut", "seen", "back", "on", "liftings",
            "delivery", "redelivery", "period", "min", "max", "hire", "rate", "unit", "extras", "fuels", "notices", "extensions", "purchases", "ports", "freight", "cycle", "laycan", "est", "act", "fix", "side", "action", "changes", "extension", "purchase"];
        Value::Object((0..self.roll(9)).map(|_| (KEYS[self.roll(KEYS.len())].to_string(), self.value(deep))).collect())
    }
}

#[test]
fn odd_input_never_breaks_it() {
    let app = sampled();
    app.host.stand_in(|_, _| Err("timed out".into()));
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let methods = app.contract()["methods"].clone();
    let methods: Vec<&str> = methods.as_array().unwrap().iter().filter_map(Value::as_str).filter(|m| !m.starts_with("paper") && *m != "sample.clear" && *m != "delete").collect();
    let tools = app.contract()["tools"].clone();
    for i in 0..15_000 {
        let mut args = dice.object(4);
        if i % 2 == 0 {
            args["id"] = json!(dice.roll(13) + 1);
        }
        if i % 3 == 0 {
            let tool = &tools[dice.roll(tools.as_array().unwrap().len())];
            let name = tool["name"].as_str().unwrap();
            if name.ends_with("export") || name.ends_with("sample") {
                continue;
            }
            if let Some(acts) = tool["inputSchema"]["properties"]["action"]["enum"].as_array() {
                args["action"] = acts[dice.roll(acts.len())].clone();
            }
            if let Err(e) = app.tool(name, &args, None, false) {
                assert!(!["error.", "bad.", "why."].iter().any(|k| e.1.starts_with(k)), "{name} {args}: {}", e.1);
            }
            let _ = app.card(name, &args, "ko");
        } else {
            let method = methods[dice.roll(methods.len())];
            let _ = app.call(method, &args);
        }
    }
    for view in ["state", "due", "list", "options"] {
        call(&app, view, json!({}));
    }
    let ids: Vec<i64> = store::all(&app).unwrap().recs.iter().map(|r| r.id).collect();
    for id in ids {
        call(&app, "open", json!({ "id": id }));
        call(&app, "paper", json!({ "id": id, "turns": true }));
    }
}
